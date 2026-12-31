/* What the server knows of the two languages in which monsters, items, rooms and zones are
 * programmed, and what it makes of the shipped files: this program is linked with the server's own
 * objects (compile::driver) and has no list of its own. conformance/src/program_list.rs reads it.
 *
 * In the folder that the server would run in, it boots what boot_db (db.c) boots for them. Then it
 * prints a line for each thing, with a tab between its parts:
 *
 *   trigger NAME                    mprog_trigger_list, mprog_embedded_list and
 *   function NAME                   mprog_bracketed_list (mobprog2.c)
 *   block NAME
 *   operator WHOSE TEXT             what Variable::Math and Variable::MathAssign (varfunc.h) take
 *                                   for two numbers: new and assign; mprog_veval or mprog_seval
 *                                   (mobprog.c): old
 *   variable LETTER                 what mprog_translate knows, written after a $
 *   program OWNER NUMBER NAME HEAD CODE
 *                                   a function of a script (the newer language)
 *   constant OWNER NUMBER NAME VALUE
 *                                   what a #define in a script gave a name
 *   old NUMBER TRIGGER HEAD CODE    a program of a monster (the older one)
 *   special OWNER NUMBER PROCEDURE RESULT
 *                                   an entry of spec_assign.c: none if there is no such thing,
 *                                   or the procedure that its owner has once there is one of it
 *   assigned PROCEDURE              what any monster, item or room has in the end
 *
 * then "ready", and answers questions, a line for each line:
 *
 *   check NAME       1 if a program of the older language can ask it (mprog_do_ifchck)
 *   command WORD     the command that a monster gives with this word, or -
 *   mob NUMBER       1 if there is one, or 0. The same for object and room.
 *   zone ROOM        the place in the table of the zone with this room
 *   mpstat ARGUMENT  what a god reads for it: a page is = and its text in hexadecimal, and a line is
 *                    - and its text, each with a space in front. The same for opstat and rpstat.
 *
 * Head and code are in hexadecimal. A procedure is an address, for nm to name. */

#include "programs.h"
#include <link.h>

/* How often one of the languages complained to the log. */
static int complaints;
static void complain(const char *, int = 0) { complaints++; }

#define log_msg complain
#define AGAIN 2
#include "mobprog2.c"
#undef AGAIN
#define AGAIN 3
#include "mobprog.c"
#undef log_msg
#undef AGAIN
#define AGAIN 4
#include "spec_assign.c"
#undef AGAIN

/* What a god reads of programs. */
static void shows(const char *how, const char *text)
{
    printf(" %s", how);
    hex(text);
}
static void shows_page(struct string_block *text, struct char_data *) { shows("=", text->data); }
static void shows_line(const char *text, struct char_data *) { shows("-", text); }
static void shows_text(struct char_data *, const char *text, ...) { shows("-", text); }

#define page_string_block shows_page
#define send_to_char_formatted shows_line
#define cprintf shows_text
#define AGAIN 5
#include "mobcmd.c"
#undef AGAIN
#define AGAIN 6
#define attack_hit_type NUMBERED(attack_hit_type_, AGAIN) /* spells.h has no guard */
#include "act.info.c"
#undef attack_hit_type
#undef AGAIN
#undef cprintf
#undef send_to_char_formatted
#undef page_string_block

static int slide_of(struct dl_phdr_info *program, size_t, void *slide)
{
    *(size_t *)slide = program->dlpi_addr;
    return 1; /* the program comes first */
}

static unsigned long address(spec_proc_func procedure)
{
    static size_t slide;
    static int known = dl_iterate_phdr(slide_of, &slide);
    (void)known;
    return procedure ? (unsigned long)procedure - slide : 0;
}

/* ---- What the languages have ---- */

static void try_operator(char *tried)
{
    char word[] = "a", again[] = "a";
    Variable one, two, sum;

    one.SetData(1L);
    two.SetData(1L);
    complaints = 0;
    sum.Math(&one, &two, tried);
    if (!complaints) printf("operator\tnew\t%s\n", tried);
    complaints = 0;
    one.MathAssign(tried, &two);
    if (!complaints) printf("operator\tassign\t%s\n", tried);
    complaints = 0;
    mprog_veval(1, tried, 1);
    bool of_numbers = !complaints;
    complaints = 0;
    mprog_seval(word, tried, again);
    if (of_numbers || !complaints) printf("operator\told\t%s\n", tried);
}

/* All of up to three marks. */
static void operators(void)
{
    static const char marks[] = "=!<>/&|+-*^~%";
    char tried[4] = "";

    for (const char *a = marks; *a; a++)
        for (const char *b = marks + strlen(marks); b >= marks; b--)
            for (const char *c = marks + strlen(marks); c >= marks; c--) {
                if (!*b && *c) continue;
                tried[0] = *a;
                tried[1] = *b;
                tried[2] = *c;
                try_operator(tried);
            }
}

/* With a monster alone in the world, about whom everything is asked. */
static void variables(struct char_data *monster)
{
    char text[MAX_INPUT_LENGTH];
    Held nothing;

    for (int letter = ' ' + 1; letter < 127; letter++) {
        complaints = 0;
        mprog_translate(letter, text, monster, monster, 0, nothing, monster);
        if (!complaints) printf("variable\t%c\n", letter);
    }
}

static void languages(struct char_data *monster)
{
    for (int i = 0; mprog_trigger_list[i]; i++) printf("trigger\t%s\n", mprog_trigger_list[i]);
    for (int i = 0; mprog_embedded_list[i]; i++) printf("function\t%s\n", mprog_embedded_list[i]);
    for (int i = 0; mprog_bracketed_list[i].name; i++)
        printf("block\t%s\n", mprog_bracketed_list[i].name);
    operators();
    variables(monster);
}

/* ---- What the files have ---- */

static void special(const char *owner, struct special_proc_entry *entry, spec_proc_func *has)
{
    printf("special\t%s\t%d\t%lx\t", owner, entry->vnum, address(entry->proc));
    if (has)
        printf("%lx\n", address(*has));
    else
        printf("none\n");
}

static void specials(void)
{
    for (int i = 0; i <= top_of_mobt; i++)
        if (mob_index[i].func) extract_char(make_mobile(i, REAL)); /* as interpose/inventory.cc */
    for (struct special_proc_entry *e = mob_specials; e->vnum; e++) {
        int mob = real_mobile(e->vnum);
        special("mob", e, mob < 0 ? 0 : &mob_index[mob].func);
    }
    for (struct special_proc_entry *e = obj_specials; e->vnum; e++) {
        int object = real_object(e->vnum);
        special("object", e, object < 0 ? 0 : &obj_index[object].func);
    }
    for (struct special_proc_entry *e = room_specials; e->vnum; e++) {
        struct room_data *room = real_roomp(e->vnum);
        special("room", e, room ? &room->funct : 0);
    }
    for (int i = 0; i <= top_of_mobt; i++)
        if (mob_index[i].func) printf("assigned\t%lx\n", address(mob_index[i].func));
    for (int i = 0; i <= top_of_objt; i++)
        if (obj_index[i].func) printf("assigned\t%lx\n", address(obj_index[i].func));
    for (room_num number = 0; number < WORLD_SIZE; number++) {
        struct room_data *room = real_roomp(number);
        if (room && room->funct) printf("assigned\t%lx\n", address(room->funct));
    }
}

static void ask(void (*command)(struct char_data *, char *, int), struct char_data *monster, char *about)
{
    /* Whoever is no god reads nothing. */
    command(monster, about, 0);
    SET_BIT(monster->specials.mob_act, ACT_IMMORTAL);
    command(monster, about, 0);
    REMOVE_BIT(monster->specials.mob_act, ACT_IMMORTAL);
    putchar('\n');
}

static void answer(struct char_data *monster, char *what, char *about)
{
    char check[MAX_STRING_LENGTH];
    Held nothing;

    if (!strcmp(what, "check")) {
        sprintf(check, "%s($i,$i) == 1", about); /* some ask about two */
        puts(mprog_do_ifchck(check, monster, monster, 0, nothing, monster) == -2 ? "0" : "1");
    } else if (!strcmp(what, "command")) {
        struct command_info *found = lookup_command(about, 0);
        puts(found ? found->name : "-");
    } else if (!strcmp(what, "mob"))
        puts(real_mobile(atoi(about)) < 0 ? "0" : "1");
    else if (!strcmp(what, "object"))
        puts(real_object(atoi(about)) < 0 ? "0" : "1");
    else if (!strcmp(what, "room"))
        puts(real_roomp(atol(about)) ? "1" : "0");
    else if (!strcmp(what, "zone"))
        printf("%d\n", real_roomp(atol(about))->zone);
    else if (!strcmp(what, "mpstat"))
        ask(do_mpstat, monster, about);
    else if (!strcmp(what, "opstat"))
        ask(do_opstat, monster, about);
    else if (!strcmp(what, "rpstat"))
        ask(do_rpstat, monster, about);
    else {
        fprintf(stderr, "program_list: %s?\n", what);
        exit(1);
    }
}

int main()
{
    char line[1000];

    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    boot_programs();

    struct char_data *monster = make_mobile(0, REAL);
    char_to_room(monster, 1);
    languages(monster);
    programs();
    specials();
    printf("ready\n");
    fflush(stdout);
    while (fgets(line, sizeof line, stdin)) {
        char *about = strchr(line, '\t');
        line[strcspn(line, "\n")] = 0;
        if (!about) {
            fprintf(stderr, "program_list: no tab in \"%s\"\n", line);
            exit(1);
        }
        *about++ = 0;
        answer(monster, line, about);
        fflush(stdout);
    }
    return 0;
}
