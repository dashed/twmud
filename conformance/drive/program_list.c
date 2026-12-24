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
 *
 * Head and code are in hexadecimal. A procedure is an address, for nm to name. */

#define main server_main
#include "main.c"
#undef main

#include <link.h>

/* How often one of the languages complained to the log. */
static int complaints;
static void complain(const char *, int = 0) { complaints++; }

/* Everything that these include, before log_msg gets another name in them. */
#include "utility.h"
#include "mobprog2.h"
#include "varfunc.h"
#include "find.h"
#include "proto.h"
#include "interpreter.h"
#include "opinion.h"
#include "track.h"
#include "util_str.h"
#include "fight.h"
#include "handler.h"
#include "cmdtab.h"
#include "db.random.h"

/* The end of db.h is outside its guard, so each file that includes it once more defines these once
 * more: under a name with a number of its own. */
#define NUMBERED_(name, number) name##number
#define NUMBERED(name, number) NUMBERED_(name, number)
#define ban_list_element NUMBERED(ban_list_element_, AGAIN)
#define special_affect_type NUMBERED(special_affect_type_, AGAIN)
#define specialaffects NUMBERED(specialaffects_, AGAIN)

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

static void code(const char *head, const char *text)
{
    putchar('\t');
    for (; *head; head++) printf("%02x", (unsigned char)*head);
    putchar('\t');
    for (; *text; text++) printf("%02x", (unsigned char)*text);
    putchar('\n');
}

static void scripts(const char *owner, long number, Function *f, Variable *constants)
{
    for (; constants; constants = constants->next) {
        printf("constant\t%s\t%ld\t%s\t", owner, number, constants->name);
        if (constants->type == 0)
            printf("%ld\n", constants->Value());
        else
            printf("type %d\n", constants->type);
    }
    for (; f; f = f->next) {
        printf("program\t%s\t%ld\t%s", owner, number, f->name);
        code(f->argbuf, f->code);
    }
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
    char text[MAX_STRING_LENGTH];

    for (int letter = ' ' + 1; letter < 127; letter++) {
        complaints = 0;
        mprog_translate(letter, text, monster, monster, 0, 0, monster);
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

static void programs(void)
{
    for (int i = 0; i <= top_of_mobt; i++) {
        scripts("mob", mob_index[i].virt, mob_index[i].mobprogs2, mob_index[i].global_vars);
        for (MPROG_DATA *old = mob_index[i].mobprogs; old; old = old->next) {
            printf("old\t%d\t%s", mob_index[i].virt, mprog_type_to_name(old->type));
            code(old->arglist, old->comlist);
        }
    }
    for (int i = 0; i <= top_of_objt; i++)
        scripts("object", obj_index[i].virt, obj_index[i].objprogs2, obj_index[i].global_vars);
    for (room_num number = 0; number < WORLD_SIZE; number++)
        if (struct room_data *room = real_roomp(number))
            scripts("room", number, room->roomprogs2, room->global_vars);
    for (int z = 0; z <= top_of_zone_table; z++)
        scripts("zone", z, zone_table[z].zoneprogs2, zone_table[z].global_vars);
}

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

static void answer(struct char_data *monster, char *what, char *about)
{
    char check[MAX_STRING_LENGTH];

    if (!strcmp(what, "check")) {
        sprintf(check, "%s($i,$i) == 1", about); /* some ask about two */
        puts(mprog_do_ifchck(check, monster, monster, 0, 0, monster) == -2 ? "0" : "1");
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
    else {
        fprintf(stderr, "program_list: %s?\n", what);
        exit(1);
    }
}

int main()
{
    char line[1000];

    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    event_init();
    pulse = 1;

    boot_mobiles(MOB_FILE);
    boot_mprog();
    boot_mprog2(0);
    setup_random_tree();
    boot_objects(OBJ_FILE);
    boot_oprog2(0);
    init_world();
    boot_zones(ZONE_FILE);
    boot_zprog2(0);
    boot_world(WORLD_FILE);
    boot_rprog2(0);
    renum_zone_table();
    assign_command_pointers();
    assign_mobiles();
    assign_objects();
    assign_rooms();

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
        *about++ = 0;
        answer(monster, line, about);
        fflush(stdout);
    }
    return 0;
}
