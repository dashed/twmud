/* Who has left the game, and when their memory is given back: this program is linked with the
 * server's own objects (compile::driver) and takes people and items out of the game with the
 * server's own functions, while the server's own programs run. In handler.c, which it includes,
 * only what gives memory back and what writes the log has another name, to count it. The list of
 * those whose memory is still to be given back is static there. src/bin/gone-driver.rs reads it.
 *
 * Each line of its input is a step:
 *
 *   come monster|item|player      things have the numbers 0, 1, ... in the order in which they come
 *   leave N                       with the pointer that it was made with, whatever became of it
 *   put N                         into a room, a fight, a group, an inventory and all else that there is, first
 *                                 through all entrances together, and then each has to refuse by itself
 *   forget N                      the server forgets that it has left: a deliberate mistake
 *   enter N                       a player at the menu plays again
 *   begin new|old                 a program in the newer or older language begins. It gives one
 *                                 command, and the steps up to `finish' happen while that is done.
 *   finish
 *   pulse                         the end of a pulse in the main loop
 *   end                           all is over, and the next line is about an empty game
 *
 * and it answers `end' with "over", and each other step with a line: how many programs run, 1 if the log says that
 * somebody who has left would do something, and for each thing 1 if it is in the game, 1 if it is in anything there, how
 * often it is in the list, how often its memory was given back, and 1 if the log has said that of it.
 *
 * A step that takes a minute ends the program. Whoever is put into a room twice makes a list that
 * goes round, and who goes through that one never comes to its end. */

#include "programs.h"

#include <signal.h>
#include <stdarg.h>
#include <sys/wait.h>

enum { LONGEST_STEP = 60 };
enum { MOST = 100, HERALD = 3009, MONSTER = 3010, LOAF = 3010, ROOM = 3001, NO_MORE = 2 };
static struct thing { char kind; void *there; int freed, got_items, told; } things[MOST];
static int count, said, running;

/* Whether the log has said of it that it would do something. Its memory may be gone. */
static int told(struct thing *it)
{
    if (!it->freed)
        it->told = it->kind == 'i' ? ((struct obj_data *)it->there)->gone_told
                                   : ((struct char_data *)it->there)->gone_told;
    return it->told;
}
static void gave_back(const void *memory)
{
    for (int i = 0; i < count; i++)
        if (things[i].there == memory) {
            told(&things[i]);
            things[i].freed++;
        }
}
static void counted_free_char(struct char_data *ch)
{
    gave_back(ch);
    free_char(ch);
}
static void counted_free_obj(struct obj_data *obj)
{
    gave_back(obj);
    free_obj(obj);
}
static void noted(const char *format, ...)
{
    if (strstr(format, "has left the game, and would")) said = 1;
}

static void given(struct char_data *ch, char *line, int force);

#define AGAIN 2
#define free_char counted_free_char
#define free_obj counted_free_obj
#define dlog noted
#include "handler.c"
#undef free_char
#undef free_obj
#undef dlog
#undef AGAIN
#define command_interpreter given
#define AGAIN 3
#include "mobprog2.c"
#undef AGAIN
#define AGAIN 4
#include "mobprog.c"
#undef command_interpreter

static struct char_data *herald, *speaker;

static struct char_data *new_player(const char *name)
{
    struct char_data *ch;
    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ss_make(name);
    ch->player.short_descr = ss_make(name);
    ch->player.title = ss_make("is here");
    ch->race = RACE_HUMAN;
    ch->points.max_hit = ch->points.hit = 50;
    ch->specials.position = POSITION_STANDING;
    CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    CREATE(ch->desc, struct descriptor_data, 1);
    ch->desc->character = ch;
    ch->desc->connected = CON_PLYNG;
    connected++;
    has_come(ch);
    char_to_room(ch, ROOM);
    return ch;
}

/* Whether it is in anything, or anything in it, as far as itself and the herald know. */
static int is_inside(const struct thing *it)
{
    if (it->freed) return 0;
    if (it->got_items) return 1;
    if (it->kind == 'i') {
        struct obj_data *obj = (struct obj_data *)it->there;
        return obj->in_room != NOWHERE || obj->carried_by || obj->equipped_by || obj->in_obj || obj->contains;
    }
    struct char_data *ch = (struct char_data *)it->there;
    int worn = 0, led = 0;
    for (int i = 0; i < MAX_WEAR; i++) worn |= ch->equipment[i] != 0;
    for (struct follow_type *k = herald->followers; k; k = k->next) led |= k->follower == ch;
    for (struct char_data *k = real_roomp(ROOM)->people; k; k = k->next_in_room) led |= k == ch;
    return worn || led || ch->in_room != NOWHERE || ch->specials.fighting || ch->master || ch->followers ||
        ch->affected || ch->carrying || herald->specials.fighting == ch || herald->master == ch ||
        Hates(herald, ch) || Fears(herald, ch);
}

static struct obj_data *a_loaf(void) { return make_object(real_object(LOAF), REAL); }

static int items(void)
{
    int all = 0;
    struct obj_data *obj;
    EACH_OBJECT(iter, obj) all += !obj->gone;
    END_AITER(iter);
    return all;
}

static bool *is_told(struct thing *it)
{
    return it->kind == 'i' ? &((struct obj_data *)it->there)->gone_told
                           : &((struct char_data *)it->there)->gone_told;
}

/* The name of the first entrance that does not refuse by itself whoever has left. An entrance
   refuses if it says so, and nothing changes: nobody is hurt, no number is drawn, and nobody is
   anywhere. Behind many of them comes another one that refuses, too, so that a gap would not show
   in what becomes of them all together. */
static const char *open_entrance(struct thing *it)
{
    struct obj_data *obj = (struct obj_data *)it->there, *loaf;
    struct char_data *ch = (struct char_data *)it->there;
    struct affected_type effect;
    char smile[] = "smile";
    const int before = items();
    const int hits = herald->points.hit;

#define ASK(entrance)                                                                        \
    do {                                                                                     \
        loaf = a_loaf();                                                                     \
        *is_told(it) = FALSE;                                                                \
        srandom(1);                                                                          \
        const long first = random();                                                         \
        srandom(1);                                                                          \
        entrance;                                                                            \
        const bool drew = random() != first;                                                 \
        if (!loaf->gone) extract_obj(loaf);                                                  \
        if (!*is_told(it) || drew || items() != before || herald->points.hit != hits || is_inside(it)) \
            return #entrance;                                                                \
    } while (0)

    if (it->kind == 'i') {
        ASK(obj_to_room(obj, ROOM));
        ASK(obj_to_char(obj, herald));
        ASK(equip_char(herald, obj, HOLD));
        ASK(obj_to_obj(obj, loaf));
        ASK(obj_to_obj(loaf, obj));
        ASK(extract_obj(obj));
        return 0;
    }
    memset(&effect, 0, sizeof effect);
    effect.type = SPELL_BLESS;
    effect.duration = 10;
    effect.location = APPLY_NONE;
    ASK(char_to_room(ch, ROOM));
    ASK(set_fighting(ch, herald));
    ASK(set_fighting(herald, ch));
    ASK(hit(ch, herald, TYPE_UNDEFINED));
    ASK(hit(herald, ch, TYPE_UNDEFINED));
    ASK(damage(ch, herald, 1, TYPE_HIT));
    ASK(damage(herald, ch, 1, TYPE_HIT));
    ASK(add_follower(ch, herald, 0));
    ASK(add_follower(herald, ch, 0));
    ASK(AddHated(herald, ch));
    ASK(AddFeared(herald, ch));
    ASK(affect_to_char(ch, &effect));
    ASK(obj_to_char(loaf, ch));
    ASK(equip_char(ch, loaf, HOLD));
    ASK(command_interpreter(ch, smile, 0));
    ASK(die(ch));
    ASK(extract_char(ch));
    return 0;
#undef ASK
}

/* All that puts somebody or something somewhere, with one who has left. An item that was
   for them goes with them. */
static void put(struct thing *it)
{
    int before = items();
    if (it->kind == 'i') {
        struct obj_data *obj = (struct obj_data *)it->there, *box = a_loaf();
        obj_to_room(obj, ROOM);
        obj_to_char(obj, herald);
        equip_char(herald, obj, HOLD);
        obj_to_obj(obj, box);
        obj_to_obj(box, obj);
    } else {
        struct char_data *ch = (struct char_data *)it->there;
        struct affected_type effect;
        memset(&effect, 0, sizeof effect);
        effect.type = SPELL_BLESS;
        effect.duration = 10;
        effect.location = APPLY_NONE;
        char_to_room(ch, ROOM);
        set_fighting(ch, herald);
        set_fighting(herald, ch);
        hit(ch, herald, TYPE_UNDEFINED);
        hit(herald, ch, TYPE_UNDEFINED);
        damage(ch, herald, 1, TYPE_HIT);
        damage(herald, ch, 1, TYPE_HIT);
        add_follower(ch, herald, 0);
        add_follower(herald, ch, 0);
        AddHated(herald, ch);
        AddFeared(herald, ch);
        affect_to_char(ch, &effect);
        obj_to_char(a_loaf(), ch);
        equip_char(ch, a_loaf(), HOLD);
    }
    it->got_items = items() != before;

    const bool is_gone = it->kind == 'i' ? ((struct obj_data *)it->there)->gone
                                         : ((struct char_data *)it->there)->gone;
    if (!is_gone) return;
    /* What the log has said so far is not to be changed by this. */
    const int said_before = said;
    const bool told_before = *is_told(it);
    if (const char *open = open_entrance(it)) {
        fprintf(stderr, "gone: %s does not refuse whoever has left\n", open);
        it->got_items = 1;
    }
    said = said_before;
    *is_told(it) = told_before;
}

static void state(void)
{
    printf("%d %d", running, said);
    for (int i = 0; i < count; i++) {
        int here = 0, kept = 0, inside = is_inside(&things[i]);
        struct char_data *ch;
        struct obj_data *obj;

        if (things[i].kind == 'i') {
            EACH_OBJECT(iter, obj) here |= obj == things[i].there;
            END_AITER(iter);
        } else {
            EACH_CHARACTER(iter, ch) here |= ch == things[i].there;
            END_AITER(iter);
        }
        for (struct gone_data *one = the_gone; one; one = one->next)
            kept += (one->ch ? (void *)one->ch : (void *)one->obj) == things[i].there;
        printf(" %d %d %d %d %d", here, inside, kept, things[i].freed, told(&things[i]));
    }
    putchar('\n');
    fflush(stdout);
}

static void has_no_end(int)
{
    static const char why[] = "gone: a step does not end: is somebody in a list twice?\n";
    const ssize_t written = write(2, why, sizeof why - 1);
    _exit(written < 0 ? 4 : 3);
}

/* Until the program that runs is told to finish, or all is over. */
static void steps(void)
{
    char line[64], what[32], which[32];

    while (alarm(0), fgets(line, sizeof line, stdin)) {
        alarm(LONGEST_STEP);
        *which = 0;
        sscanf(line, "%31s %31s", what, which);
        struct thing *it = &things[atoi(which)];
        said = 0;

        if (!strcmp(what, "end")) {
            printf("over\n");
            fflush(stdout);
            _exit(0);
        }
        if (!strcmp(what, "finish")) return;
        if (!strcmp(what, "begin")) {
            char words[] = "hello";
            if (*which == 'n') mprog_speech_trigger2(words, speaker);
            else mprog_speech_trigger(words, speaker);
        } else if (!strcmp(what, "pulse")) free_the_gone();
        else if (!strcmp(what, "come")) {
            it = &things[count++];
            it->kind = *which;
            if (*which == 'i') {
                struct obj_data *obj = make_object(real_object(LOAF), REAL);
                obj_to_room(obj, ROOM);
                it->there = obj;
            } else if (*which == 'p') it->there = new_player("somebody");
            else {
                struct char_data *ch = make_mobile(real_mobile(MONSTER), REAL);
                char_to_room(ch, ROOM);
                it->there = ch;
            }
        } else if (!strcmp(what, "leave")) {
            if (it->kind == 'i') extract_obj((struct obj_data *)it->there);
            else extract_char((struct char_data *)it->there);
        } else if (!strcmp(what, "put")) put(it);
        else if (!strcmp(what, "forget")) {
            if (it->kind == 'i') ((struct obj_data *)it->there)->gone = FALSE;
            else ((struct char_data *)it->there)->gone = FALSE;
        } else if (!strcmp(what, "enter")) {
            /* as enter_game in interpreter.c does it, but for the save */
            struct char_data *ch = (struct char_data *)it->there;
            ch->desc->connected = CON_PLYNG;
            connected++;
            has_come(ch);
            char_to_room(ch, ROOM);
        } else {
            fprintf(stderr, "gone: %s?\n", what);
            exit(1);
        }
        state();
    }
    _exit(NO_MORE);
}

/* The one command of a program. */
static void given(struct char_data *, char *, int)
{
    running++;
    state(); /* the answer to `begin' */
    steps();
    running--;
}

int main()
{
    boot_programs();
    struct index_data *index = &mob_index[real_mobile(HERALD)];
    static char newer[] = ">speech_prog(hello, me=$t) {\n [\n  smile\n ]\n}\n";
    TheFuncList = 0;
    TheVarList = 0;
    GetMPFunctions(newer, 2, HERALD, index, 0, 0);
    index->mobprogs2 = TheFuncList;
    CREATE(index->mobprogs, MPROG_DATA, 1);
    index->mobprogs->type = SPEECH_PROG;
    index->mobprogs->arglist = strdup("hello");
    index->mobprogs->comlist = strdup("smile\n");
    index->progtypes = SPEECH_PROG;
    herald = make_mobile(real_mobile(HERALD), REAL);
    char_to_room(herald, ROOM);
    speaker = new_player("speaker");

    /* Each game is played by a child, which reads no further than it answers. */
    int status = 0;
    while (!status) {
        pid_t child = fork();
        if (!child) {
            signal(SIGALRM, has_no_end);
            steps();
            fprintf(stderr, "gone: no program runs\n");
            _exit(1);
        }
        waitpid(child, &status, 0);
    }
    return !(WIFEXITED(status) && WEXITSTATUS(status) == NO_MORE);
}
