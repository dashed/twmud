/* What the two programming languages ask of the rest of the game, and what they do to it, call by
 * call: this program is linked with the server's own objects (compile::driver), but in mobprog.c
 * and mobprog2.c, which it includes, whatever they call has another name, a function of this
 * program that says what it was asked and what it answered. Nothing of the languages is decided
 * here. conformance/tests/suite/programs.rs reads it.
 *
 *   programs             in the folder that the server would run in
 *
 * First it prints the programs of the shipped files, as programs.h has it, and
 *
 *   room NUMBER ZONE FLAGS NAME EXITS       with DIRECTION:ROOM for each exit
 *   mob PLACE NUMBER, object PLACE NUMBER NAMES
 *                                           a place in the server's table and a number in the files
 *   zone PLACE TOP NAME                     TOP is the last room
 *
 * then "ready". Its input is a line for each request, with a space between the words; texts are
 * in hexadecimal, and "-" is an empty one. Those up to "end" are one history, and each history
 * begins with an empty world: it is played by a child of this process.
 *
 *   begin SEED                      the random numbers that follow from it
 *   program KIND NUMBER TEXT        a file with functions for a mob, object, room or zone, in place
 *                                   of those that it has. The server's own reader takes it apart.
 *   bare NUMBER                     this monster has none of its programs, in either language
 *   old NUMBER TRIGGER HEAD CODE    one more program of a monster in the older language, before
 *                                   those that it has
 *   mob NUMBER ROOM                 a monster. Characters and items have the numbers 1, 2, ... in
 *                                   the order in which they are made.
 *   player NAME ROOM SEX LEVEL
 *   item NUMBER room|held|worn|inside WHERE [PLACE]
 *   set WHO WHAT VALUE              a field, by its name in the description below. A player gets
 *                                   the `shape' of a monster that is there already.
 *   names ITEM NAMES                what the item is called from now on
 *   var KIND WHICH NAME VALUE       a variable of a character, item or room: 0:NUMBER, 1:TEXT,
 *                                   2:CHARACTER, 3:ITEM, 4:ROOM
 *   watch ROOM                      describe this room, too. Those where somebody is or comes are.
 *   time HOUR DAY MONTH YEAR, pulse N
 *   when N EVENT...                 what happens while the Nth command is carried out:
 *                                     gone WHO, lost ITEM, move WHO ROOM, again WHO (gone, and
 *                                     another one of the same kind comes), instead WHO KIND
 *                                     (but of this kind), and fire
 *   fire TRIGGER ...                what fire() below has
 *
 * A history is answered with these lines, and "over" at the end, or "died" and the signal:
 *
 *   = THING                 the language has written into this character, item or room itself
 *   ? CALL ...              a call, and
 *   : ANSWER                what it gave
 *   ! THING                 what somebody else has changed, while a call or an event went on
 *   > TRIGGER, < RESULT     a trigger, and what it returns; or "full" in place of the result if
 *                           so many are there that it is not started
 *   log TEXT                a line for the log
 *   load TEXT               the same about a file that is read
 *
 * THING is c, i, r or w for the world, with its number, and its fields. Behind "~" are those that
 * follow from others. */

#include "programs.h"

#include <stdarg.h>
#include <sys/resource.h>
#include <sys/time.h>
#include <sys/wait.h>

#include "array.h"
#include "magicutils.h"
#include "race.h"

extern struct time_info_data time_info;
void extract_obj(struct obj_data *obj);
int which_number_mobile(struct char_data *ch, struct char_data *mob);

/* ---- Bytes ---- */

static void put(const char *bytes)
{
    if (!bytes) {
        printf("none");
        return;
    }
    if (!*bytes) putchar('-');
    for (; *bytes; bytes++) printf("%02x", (unsigned char)*bytes);
}

/* The bytes that a word stands for. Each call has memory of its own, which ends with the text. */
static char *bytes(const char *hex)
{
    if (!strcmp(hex, "-")) hex = "";
    size_t count = strlen(hex) / 2;
    char *result = (char *)calloc(count + 1, 1);
    unsigned int byte;

    for (size_t i = 0; i < count; i++) {
        sscanf(hex + 2 * i, "%2x", &byte);
        result[i] = byte;
    }
    return result;
}

static char *rest_of_line;
static char *word(void)
{
    char *found = strtok_r(0, " \n", &rest_of_line);
    if (!found) {
        fprintf(stderr, "programs: a word is missing\n");
        exit(1);
    }
    return found;
}
static long number_word(void) { return atol(word()); }

/* ---- Who and what there is ---- */

/* Items that load others like themselves double with each round, so there is always a round for
   which any table is too small. MOST_THERE is where triggers end, and host.rs has it too. */
enum { MOST = 4000, MOST_THERE = 300, LONGEST = 60000 };
static struct known {
    char kind; /* c, i, r or w */
    void *thing;
    long number;
    char *said; /* the last description */
} known[MOST];
static int all_known, characters_known, items_known;

static struct known *find(char kind, const void *thing)
{
    /* the newest first: a new character can have the address of one that is gone */
    for (int i = all_known - 1; i >= 0; i--)
        if (known[i].kind == kind && known[i].thing == thing) return &known[i];
    return 0;
}

static struct known *meet(char kind, void *thing)
{
    struct known *found = find(kind, thing);
    if (found) return found;
    if (all_known == MOST) {
        fprintf(stderr, "programs: too many things\n");
        exit(1);
    }
    found = &known[all_known++];
    found->kind = kind;
    found->thing = thing;
    found->said = strdup("");
    found->number = kind == 'c' ? ++characters_known : kind == 'i' ? ++items_known
                    : kind == 'r' ? ((struct room_data *)thing)->number : 0;
    return found;
}

static long number_of(char kind, const void *thing)
{
    if (!thing) return 0;
    struct known *found = find(kind, thing);
    return found ? found->number : -1;
}
static long who(const struct char_data *ch) { return number_of('c', ch); }
static long which(const struct obj_data *obj) { return number_of('i', obj); }

static void *numbered(char kind, long number)
{
    for (int i = 0; i < all_known; i++)
        if (known[i].kind == kind && known[i].number == number) return known[i].thing;
    return 0;
}
static struct char_data *character(long number) { return (struct char_data *)numbered('c', number); }
static struct obj_data *item(long number) { return (struct obj_data *)numbered('i', number); }

static struct room_data *watched(long number)
{
    struct room_data *room = real_roomp(number);
    if (room) meet('r', room);
    return room;
}

/* ---- What they are like ---- */

static char text[LONGEST], *text_end;
static void add(const char *format, ...)
{
    va_list arguments;
    va_start(arguments, format);
    text_end += vsnprintf(text_end, text + LONGEST - text_end, format, arguments);
    va_end(arguments);
    if (text_end >= text + LONGEST) abort();
}
static void add_text(const char *name, const char *bytes)
{
    add(" %s=", name);
    if (!bytes) add("none");
    else if (!*bytes) add("-");
    for (; bytes && *bytes; bytes++) add("%02x", (unsigned char)*bytes);
}

static void add_value(Variable *v)
{
    add("%d:", v->type);
    switch (v->type) {
    case 0: add("%ld", v->Value()); break;
    case 1:
        for (const char *c = v->CValue(); *c; c++) add("%02x", (unsigned char)*c);
        break;
    case 2: add("%ld", who((struct char_data *)v->Value())); break;
    case 3: add("%ld", which((struct obj_data *)v->Value())); break;
    case 4: {
        struct room_data *room = (struct room_data *)v->Value();
        add("%ld", room ? room->number : -1L);
    }
    }
}

static void add_variables(Variable *v)
{
    add(" vars=");
    for (; v; v = v->next) {
        for (const char *c = v->name; *c; c++) add("%02x", (unsigned char)*c);
        add(":");
        add_value(v);
        add(",");
    }
}

static void add_items(const char *name, struct obj_data *first)
{
    add(" %s=", name);
    for (; first; first = first->next_content) add("%ld,", which(first));
}

static void describe_character(struct char_data *ch)
{
    add(" nr=%d virt=%d room=%ld pos=%d act=%lu flags=%lu aff=%lu aff2=%lu", ch->nr,
        mob_index[ch->nr].virt, ch->in_room, GET_POS(ch), ch->specials.mob_act,
        ch->specials.flags, AFF_FLAGS(ch), AFF2_FLAGS(ch));
    add(" hit=%d mana=%d exp=%ld home=%d persist=%d hunting=%d fighting=%ld master=%ld",
        GET_HIT(ch), GET_MANA(ch), (long)GET_EXP(ch), GET_HOME(ch), ch->persist,
        ch->hunt_info != 0, who(ch->specials.fighting), who(ch->master));
    add(" gold=%d align=%d class=%d sex=%d race=%d trust=%d mpstate=%d qnum=%d", GET_GOLD(ch),
        ch->specials.alignment, ch->player.clss, ch->player.sex, ch->race, ch->player.trust,
        ch->player.mpstate, ch->player.qnum);
    add_text("name", GET_REAL_NAME(ch));
    add_text("inshape", ss_data(ch->player.name));
    add_text("short", GET_NAME(ch));
    add_text("title", GET_TITLE(ch));
    add_text("desc", ss_data(ch->player.description));
    add_text("long", ss_data(ch->player.long_descr));
    add(" worn=");
    for (int i = 0; i < MAX_WEAR; i++)
        if (ch->equipment[i]) add("%d:%ld,", i, which(ch->equipment[i]));
    add_items("carrying", ch->carrying);
    add(" followers=");
    for (struct follow_type *f = ch->followers; f; f = f->next) add("%ld,", who(f->follower));
    add_variables(ch->player.vars);
    add(" ~ level=%d maxhit=%d maxmana=%d clan=%d immortal=%d awake=%d", GetMaxLevel(ch),
        GET_MAX_HIT(ch), GET_MAX_MANA(ch), ch->player.guildinfo.inguild(), IS_IMMORTAL(ch) != 0,
        AWAKE(ch) != 0);
    add_text("he", HSSH(ch));
    add_text("him", HMHR(ch));
    add_text("his", HSHR(ch));
}

/* The place among all items that have the first name of this one, as GetUName counts them. That
 * may be in the middle of using what fname gave it, so this one keeps its hands off. */
static int place_among_items(struct obj_data *of)
{
    struct obj_data *obj;
    int count = 0;

    EACH_OBJECT(iter, obj) {
        char first[100], *end = first;
        for (const char *name = OBJ_NAME(obj); isalpha(*name) && end < first + 99; name++)
            *end++ = *name;
        *end = 0;
        if (isname(first, OBJ_NAME(of))) count++;
        if (obj == of) break;
    } END_AITER(iter);
    return count;
}

static void describe_item(struct obj_data *obj)
{
    add(" nr=%d virt=%d wear=%lu extra=%lu room=%ld by=%ld on=%ld in=%ld tick=%d type=%d",
        obj->item_number, obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt,
        (unsigned long)obj->obj_flags.wear_flags, (unsigned long)obj->obj_flags.extra_flags,
        obj->in_room, who(obj->carried_by), who(obj->equipped_by), which(obj->in_obj),
        obj->obj_flags.tick, obj->obj_flags.type_flag);
    add(" values=%d,%d,%d,%d,", obj->obj_flags.value[0], obj->obj_flags.value[1],
        obj->obj_flags.value[2], obj->obj_flags.value[3]);
    add_text("name", OBJ_NAME(obj));
    add_text("short", OBJ_SHORT(obj));
    add_text("desc", OBJ_DESC(obj));
    add_items("contains", obj->contains);
    add_variables(obj->vars);
    add(" ~ place=%d", place_among_items(obj));
}

static void describe_room(struct room_data *room)
{
    add(" zone=%d flags=%lu", room->zone, (unsigned long)room->room_flags);
    add_text("name", room->name);
    add(" exits=");
    for (int i = 0; i < NUM_OF_DIRS; i++)
        if (room->dir_option[i]) add("%d:%ld,", i, (long)room->dir_option[i]->to_room);
    add(" people=");
    for (struct char_data *ch = room->people; ch; ch = ch->next_in_room) add("%ld,", who(ch));
    add_items("contents", room->contents);
    add_variables(room->vars);
}

static void describe_world(void)
{
    struct char_data *ch;
    struct obj_data *obj;

    add(" characters=");
    EACH_CHARACTER(iter, ch) { add("%ld,", who(ch)); } END_AITER(iter);
    add(" items=");
    EACH_OBJECT(iter2, obj) { add("%ld,", which(obj)); } END_AITER(iter2);
}

/* Who and what is there and not known yet: made by the server itself. */
static void meet_all(void)
{
    struct char_data *ch;
    struct obj_data *obj;

    EACH_CHARACTER(iter, ch) { meet('c', ch); } END_AITER(iter);
    EACH_OBJECT(iter2, obj) { meet('i', obj); } END_AITER(iter2);
}

/* Say what is not as it was said to be the last time. */
static void changes(char mark)
{
    meet_all();
    for (int i = 0; i < all_known; i++) {
        struct known *k = &known[i];
        if (!k->thing) continue;
        text_end = text;
        *text = 0;
        add("%c %ld", k->kind, k->number);
        switch (k->kind) {
        case 'c': describe_character((struct char_data *)k->thing); break;
        case 'i': describe_item((struct obj_data *)k->thing); break;
        case 'r': describe_room((struct room_data *)k->thing); break;
        case 'w': describe_world(); break;
        }
        if (!strcmp(text, k->said)) continue;
        free(k->said);
        k->said = strdup(text);
        printf("%c %s\n", mark, text);
    }
}

/* Somebody or something is not there any more. */
static void forget(char kind, void *thing)
{
    struct known *found = find(kind, thing);
    if (!found) return;
    found->thing = 0;
    printf("! gone %c %ld\n", kind, found->number);
}

static bool is_there(struct char_data *wanted)
{
    struct char_data *ch;
    bool found = false;
    EACH_CHARACTER(iter, ch) { if (ch == wanted) found = true; } END_AITER(iter);
    return found;
}
static bool is_there(struct obj_data *wanted)
{
    struct obj_data *obj;
    bool found = false;
    EACH_OBJECT(iter, obj) { if (obj == wanted) found = true; } END_AITER(iter);
    return found;
}
static bool is_full(void)
{
    int there = 0;
    for (int i = 0; i < all_known; i++)
        if (known[i].thing && (known[i].kind == 'c' || known[i].kind == 'i')) there++;
    return there > MOST_THERE;
}
static void forget_who_is_gone(void)
{
    for (int i = 0; i < all_known; i++) {
        struct known k = known[i];
        if (!k.thing) continue;
        if (k.kind == 'c' ? !is_there((struct char_data *)k.thing)
                          : k.kind == 'i' && !is_there((struct obj_data *)k.thing))
            forget(k.kind, k.thing);
    }
}

/* ---- What is asked and done ---- */

static void ask(const char *format, ...)
{
    va_list arguments;
    changes('=');
    va_start(arguments, format);
    printf("? ");
    vprintf(format, arguments);
    va_end(arguments);
}
static void done(void)
{
    putchar('\n');
    changes('!');
    printf(":\n");
}
static void given(long answer)
{
    changes('!');
    printf(": %ld\n", answer);
}

static unsigned long draws;
static long draw(long below)
{
    draws = draws * 6364136223846793005UL + 1442695040888963407UL;
    return (long)((draws >> 33) % below);
}

/* The second generator of the server begins with the time. A new item draws from it, too: one in 25
 * has a property, and is called something else. */
void init_mm();
int gettimeofday(struct timeval *now, void *) __THROW
{
    now->tv_sec = draws >> 33;
    now->tv_usec = 0;
    return 0;
}

static int asked_number(int from, int to)
{
    int answer = from;
    ask("number %d %d\n", from, to);
    if (to > from) {
        long wide = (long)to - from + 1, kind = draw(8);
        answer = kind == 0 ? from : kind == 1 ? to : from + (int)draw(wide);
    }
    given(answer);
    return answer;
}

static int asked_dice(int count, int sides)
{
    ask("dice %d %d\n", count, sides);
    int answer = count > 0 && sides > 0 ? count + (int)draw(count * (long)(sides - 1) + 1) : 0;
    given(answer);
    return answer;
}

#define ASK_WHO(call, format, ...) \
    do { \
        ask(format, __VA_ARGS__); \
        struct char_data *answer = call; \
        given(who(answer)); \
        return answer; \
    } while (0)
#define ASK_WHICH(call, format, ...) \
    do { \
        ask(format, __VA_ARGS__); \
        struct obj_data *answer = call; \
        given(which(answer)); \
        return answer; \
    } while (0)

static void name_word(const char *name) { putchar(' '); put(name); putchar('\n'); }

static struct char_data *asked_get_char(char *name)
{
    ask("get_char");
    name_word(name);
    struct char_data *answer = get_char(name);
    given(who(answer));
    return answer;
}
static struct char_data *asked_get_char_room(char *name, long room)
{
    ask("get_char_room %ld", room);
    name_word(name);
    struct char_data *answer = get_char_room(name, room);
    given(who(answer));
    return answer;
}
static struct obj_data *asked_get_obj(char *name)
{
    ask("get_obj");
    name_word(name);
    struct obj_data *answer = get_obj(name);
    given(which(answer));
    return answer;
}
static struct obj_data *asked_get_obj_vis(struct char_data *ch, char *name)
{
    ask("get_obj_vis %ld", who(ch));
    name_word(name);
    struct obj_data *answer = get_obj_vis(ch, name);
    given(which(answer));
    return answer;
}
/* A list is named by its first item. */
static struct obj_data *asked_get_obj_in_list(char *name, struct obj_data *list)
{
    ask("get_obj_in_list %ld", which(list));
    name_word(name);
    struct obj_data *answer = get_obj_in_list(name, list);
    given(which(answer));
    return answer;
}
static struct obj_data *asked_get_obj_in_list_num(int number, struct obj_data *list)
{
    ASK_WHICH(get_obj_in_list_num(number, list), "get_obj_in_list_num %ld %d\n", which(list),
              number);
}
/* The rand_prog of an item asks whether somebody has it, and at once again who that is. The two are
 * one question here. */
static struct char_data *asked_char_holding(struct obj_data *obj, const char *where)
{
    static struct obj_data *asked;
    int is_trigger = !strcmp(where, "oprog_random_trigger");

    if (is_trigger && asked == obj) {
        asked = NULL;
        return char_holding(obj);
    }
    asked = is_trigger && char_holding(obj) ? obj : NULL;
    ASK_WHO(char_holding(obj), "char_holding %ld\n", which(obj));
}
static int asked_which_number(struct char_data *ch, struct char_data *of)
{
    ask("which_number_mobile %ld %ld\n", who(ch), who(of));
    int answer = which_number_mobile(ch, of);
    given(answer);
    return answer;
}
static int asked_can_see(struct char_data *ch, struct char_data *of)
{
    ask("CAN_SEE %ld %ld\n", who(ch), who(of));
    int answer = CAN_SEE(ch, of) != 0;
    given(answer);
    return answer;
}
static int asked_can_see_obj(struct char_data *ch, struct obj_data *of)
{
    ask("CAN_SEE_OBJ %ld %ld\n", who(ch), which(of));
    int answer = CAN_SEE_OBJ(ch, of) != 0;
    given(answer);
    return answer;
}
/* Only a name that is in the list is told: LoadObjOnChar asks about all items there are. */
static int asked_isname(const char *name, const char *names)
{
    int answer = isname(name, names);
    if (answer) {
        ask("isname");
        printf(" ");
        put(name);
        name_word(names);
        given(answer);
    }
    return answer;
}

static struct obj_data *asked_make_object(int number, int type)
{
    ask("make_object %d %d\n", number, type);
    struct obj_data *answer = make_object(number, type);
    if (answer) meet('i', answer);
    given(which(answer));
    return answer;
}
static struct obj_data *asked_create_money(int amount)
{
    ask("create_money %d\n", amount);
    struct obj_data *answer = create_money(amount);
    if (answer) meet('i', answer);
    given(which(answer));
    return answer;
}
static void asked_obj_to_char(struct obj_data *obj, struct char_data *ch)
{
    ask("obj_to_char %ld %ld", which(obj), who(ch));
    obj_to_char(obj, ch);
    done();
}
/* From now on this room is described: what the rest of the server shows. */
static void watch(long room)
{
    changes('=');
    watched(room);
    changes('!');
}
static void asked_char_from_room(struct char_data *ch)
{
    /* It can be the one where all are who were sent to a room that there is not. */
    if (ch) watch(ch->in_room);
    ask("char_from_room %ld", who(ch));
    char_from_room(ch);
    done();
}
static void asked_char_to_room(struct char_data *ch, long room)
{
    watch(room);
    ask("char_to_room %ld %ld", who(ch), room);
    char_to_room(ch, room);
    done();
}

static void told(struct char_data *ch, const char *format, ...)
{
    char line[MAX_STRING_LENGTH * 3];
    va_list arguments;
    va_start(arguments, format);
    vsnprintf(line, sizeof line, format, arguments);
    va_end(arguments);
    ask("cprintf %ld ", who(ch));
    put(line);
    done();
}
static void asked_room(const char *line, int room)
{
    ask("send_to_room %d 0 0 ", room);
    put(line);
    done();
}
static void asked_room_but(const char *line, int room, struct char_data *but)
{
    ask("send_to_room %d %ld 0 ", room, who(but));
    put(line);
    done();
}
static void asked_room_but_two(const char *line, int room, struct char_data *but,
                               struct char_data *nor)
{
    ask("send_to_room %d %ld %ld ", room, who(but), who(nor));
    put(line);
    done();
}

static void asked_hunt(struct char_data *ch, struct char_data *prey)
{
    ask("SetHunting %ld %ld", who(ch), who(prey));
    if (draw(4)) ch->hunt_info = (struct track_path *)calloc(1, sizeof(struct track_path));
    done();
}
static struct track_path *path(void)
{
    struct track_path *answer =
        draw(4) ? (struct track_path *)calloc(1, sizeof(struct track_path)) : 0;
    given(answer != 0);
    return answer;
}
static struct track_path *asked_path_to_obj(room_num from, struct obj_data *to, int most, int how)
{
    ask("path_to_obj %ld %ld %d %d\n", from, which(to), most, how);
    return path();
}
static struct track_path *asked_path_to_room(room_num from, room_num to, int most, int how)
{
    ask("path_to_room %ld %ld %d %d\n", from, to, most, how);
    return path();
}
static void asked_path_kill(struct track_path *path)
{
    ask("path_kill %d", path != 0);
    done();
}
#define ASK_ABOUT(call) \
    static void asked_##call(struct char_data *ch) \
    { \
        ask(#call " %ld", who(ch)); \
        done(); \
    }
/* This one is real: whom it is about decides whether it can run at all. */
static void asked_DeleteHatreds(struct char_data *ch)
{
    ask("DeleteHatreds %ld", who(ch));
    DeleteHatreds(ch);
    done();
}
ASK_ABOUT(stop_fighting)
ASK_ABOUT(death_cry)
static void asked_wait(struct char_data *ch, long cycle)
{
    ask("wait %ld %ld", who(ch), cycle);
    done();
}
static void asked_stop_opponents(struct char_data *ch, int room)
{
    ask("stop_opponents %ld %d", who(ch), room);
    done();
}
#define ASK_SPELL(call) \
    static int asked_##call(int spell) \
    { \
        ask(#call " %d\n", spell); \
        int answer = call(spell); \
        given(answer); \
        return answer; \
    }
ASK_SPELL(Is_Heal_Spell)
ASK_SPELL(Is_AreaFX_Spell)
ASK_SPELL(Is_Offensive_Spell)

static bool reads_a_file;
static void logged(const char *line, int = 0)
{
    if (reads_a_file) {
        printf("load ");
    } else {
        changes('=');
        printf("log ");
    }
    put(line);
    putchar('\n');
}

/* ---- What happens while a command is carried out ---- */

static struct happening { long at; char *line; } happenings[64];
static int all_happenings;
static long commands;
static void fire(void);

static void vanish(struct char_data *ch)
{
    extract_char(ch);
    forget_who_is_gone();
}

/* Nobody if there is no leader. */
static void now_follows(struct char_data *ch, struct char_data *leader)
{
    if (ch->master) stop_follower(ch);
    if (leader) add_follower(ch, leader, 0);
}

static void happen(char *line)
{
    char *copy = strdup(line), *before = rest_of_line, *what = strtok_r(copy, " \n", &rest_of_line);

    if (!strcmp(what, "fire")) fire();
    else if (!strcmp(what, "lost")) {
        struct obj_data *obj = item(number_word());
        if (obj) extract_obj(obj);
        forget_who_is_gone();
    } else {
        struct char_data *ch = character(number_word());
        if (!ch) ;
        else if (!strcmp(what, "gone")) vanish(ch);
        else if (!strcmp(what, "move")) {
            long room = number_word();
            watched(room);
            char_from_room(ch);
            char_to_room(ch, room);
        } else if (!strcmp(what, "follow")) {
            struct char_data *leader = character(number_word());
            now_follows(ch, leader == ch ? 0 : leader);
        } else if (!strcmp(what, "again") || !strcmp(what, "instead")) {
            int nr = strcmp(what, "again") ? real_mobile(number_word()) : ch->nr;
            long room = ch->in_room;
            vanish(ch);
            ch = make_mobile(nr, REAL);
            char_to_room(ch, room);
        }
    }
    changes('!');
    rest_of_line = before;
    free(copy);
}

/* It counts as command_interpreter does. */
static void asked_command(struct char_data *ch, char *line, int force)
{
    if (!program_goes_in(NULL)) return;
    ask("command %ld %d ", who(ch), force);
    put(line);
    putchar('\n');
    commands++;
    long now = commands;
    for (int i = 0; i < all_happenings; i++)
        if (happenings[i].at == now) happen(happenings[i].line);
    printf(":\n");
    program_comes_out();
}

/* ---- The two languages ---- */

#define number(from, to) asked_number(from, to)
#define dice(count, sides) asked_dice(count, sides)
#define get_char(name) asked_get_char(name)
#define get_char_room(name, room) asked_get_char_room(name, room)
#define get_obj(name) asked_get_obj(name)
#define get_obj_vis(ch, name) asked_get_obj_vis(ch, name)
#define get_obj_in_list(name, list) asked_get_obj_in_list(name, list)
#define get_obj_in_list_num(number, list) asked_get_obj_in_list_num(number, list)
#define char_holding(obj) asked_char_holding(obj, __func__)
#define which_number_mobile(ch, of) asked_which_number(ch, of)
#undef CAN_SEE
#undef CAN_SEE_OBJ
#define CAN_SEE(ch, of) asked_can_see(ch, of)
#define CAN_SEE_OBJ(ch, of) asked_can_see_obj(ch, of)
#define isname(name, names) asked_isname(name, names)
#define make_object(number, type) asked_make_object(number, type)
#define create_money(amount) asked_create_money(amount)
#define obj_to_char(obj, ch) asked_obj_to_char(obj, ch)
#define char_from_room(ch) asked_char_from_room(ch)
#define char_to_room(ch, room) asked_char_to_room(ch, room)
#define cprintf told
#define send_to_room_formatted asked_room
#define send_to_room_except_formatted asked_room_but
#define send_to_room_except_two_formatted asked_room_but_two
#define SetHunting asked_hunt
#define path_to_obj asked_path_to_obj
#define path_to_room asked_path_to_room
#define path_kill asked_path_kill
#define DeleteHatreds asked_DeleteHatreds
#define stop_fighting asked_stop_fighting
#define stop_opponents asked_stop_opponents
#define death_cry asked_death_cry
#undef WAIT_STATE
#define WAIT_STATE(ch, cycle) asked_wait(ch, cycle)
#define Is_Heal_Spell asked_Is_Heal_Spell
#define Is_AreaFX_Spell asked_Is_AreaFX_Spell
#define Is_Offensive_Spell asked_Is_Offensive_Spell
#define command_interpreter(ch, line, force) asked_command(ch, line, force)
#define log_msg logged
#define mprog_act_trigger sees

#define AGAIN 2
#include "mobprog2.c"
#undef AGAIN
#define AGAIN 3
#include "mobprog.c"

#undef get_char
#undef isname
#undef make_object
#undef char_to_room
#undef char_from_room
#undef obj_to_char
#undef mprog_act_trigger

/* What the rest of the server shows when something happens around the programs, such as that
   somebody follows somebody now. A monster sees only what a history says that it sees. */
void mprog_act_trigger(char *, struct char_data *, struct char_data *, struct obj_data *, void *)
{
}

/* ---- Triggers ---- */

/* The server never starts a trigger for somebody or something that has left. */
static bool all_there(const char *name)
{
    /* what the first words of a trigger are: a character or an item */
    static const char *const about[][2] = {
        {"c", " weather2 greet2 random2 entry2 speech2 rspeech command ocommand rcommand weather "
              "greet random entry speech acts zdeath zarena ztrack "},
        {"cc", " death2 fight2 kill2 ofight death fight health spell bribe act "},
        {"cci", " give2 give "},
        {"ic", " wear remove get drop "},
    };
    char *copy = strdup(rest_of_line), *rest = copy, name_as_word[40];
    bool there = true;

    sprintf(name_as_word, " %s ", name);
    for (int i = 0; i < 4; i++)
        if (strstr(about[i][1], name_as_word))
            for (const char *kind = about[i][0]; *kind; kind++)
                if (!numbered(*kind, atol(strtok_r(0, " \n", &rest)))) there = false;
    free(copy);
    return there;
}

static void fire(void)
{
    const char *name = word();
    int result = 0;
    bool gives = true;

    printf("> %s\n", name);
    if (is_full()) {
        printf("full\n");
        return;
    }
    if (!all_there(name)) {
        printf("<\n");
        return;
    }
#define IS(trigger) (!strcmp(name, trigger))
    if (IS("weather2")) {
        struct char_data *mob = character(number_word());
        mprog_weather_trigger2(mob, number_word());
        gives = false;
    } else if (IS("greet2")) mprog_greet_trigger2(character(number_word())), gives = false;
    else if (IS("random2")) mprog_random_trigger2(character(number_word())), gives = false;
    else if (IS("entry2")) mprog_entry_trigger2(character(number_word())), gives = false;
    else if (IS("give2")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        mprog_give_trigger2(mob, ch, item(number_word()));
        gives = false;
    } else if (IS("speech2") || IS("rspeech")) {
        struct char_data *ch = character(number_word());
        char *said = bytes(word());
        if (IS("speech2")) mprog_speech_trigger2(said, ch);
        else rprog_speech_trigger(said, ch);
        gives = false;
    } else if (IS("death2") || IS("fight2") || IS("kill2") || IS("ofight")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        if (IS("death2")) mprog_death_trigger2(mob, ch);
        else if (IS("fight2")) mprog_fight_trigger2(mob, ch);
        else if (IS("kill2")) mprog_kill_trigger2(mob, ch);
        else oprog_fight_trigger(mob, ch);
        gives = false;
    } else if (IS("command") || IS("ocommand") || IS("rcommand")) {
        struct char_data *ch = character(number_word());
        char *typed = bytes(word()), *argument = bytes(word());
        if (IS("command")) result = mprog_command_trigger(typed, argument, ch);
        else if (IS("ocommand")) result = oprog_command_trigger(typed, argument, ch);
        else result = rprog_command_trigger(typed, argument, ch);
    } else if (IS("wear") || IS("remove") || IS("get") || IS("drop")) {
        struct obj_data *obj = item(number_word());
        struct char_data *ch = character(number_word());
        if (IS("wear")) oprog_wear_trigger(obj, ch);
        else if (IS("remove")) oprog_remove_trigger(obj, ch);
        else if (IS("get")) oprog_get_trigger(obj, ch);
        else oprog_drop_trigger(obj, ch);
        gives = false;
    } else if (IS("weather")) {
        struct char_data *mob = character(number_word());
        mprog_weather_trigger(mob, number_word());
        gives = false;
    } else if (IS("spell")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        mprog_spell_trigger(mob, ch, number_word());
        gives = false;
    } else if (IS("greet")) mprog_greet_trigger(character(number_word())), gives = false;
    else if (IS("random")) mprog_random_trigger(character(number_word())), gives = false;
    else if (IS("entry")) mprog_entry_trigger(character(number_word())), gives = false;
    else if (IS("give")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        mprog_give_trigger(mob, ch, item(number_word()));
        gives = false;
    } else if (IS("bribe")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        mprog_bribe_trigger(mob, ch, number_word());
        gives = false;
    } else if (IS("speech")) {
        struct char_data *ch = character(number_word());
        mprog_speech_trigger(bytes(word()), ch);
        gives = false;
    } else if (IS("death") || IS("fight") || IS("health")) {
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        if (IS("death")) mprog_death_trigger(mob, ch);
        else if (IS("fight")) mprog_fight_trigger(mob, ch);
        else mprog_health_trigger(mob, ch);
        gives = false;
    } else if (IS("act")) {
        /* MOB ACTOR ITEM TARGET TEXT: TARGET is a character (c5) or an item (i5) */
        struct char_data *mob = character(number_word()), *ch = character(number_word());
        struct obj_data *obj = item(number_word());
        const char *target = word();
        void *vo = numbered(*target, atol(target + 1));
        sees(bytes(word()), mob, ch, obj, vo);
        gives = false;
    } else if (IS("acts")) mprog_run_acts(character(number_word())), gives = false;
    else if (IS("orandom")) oprog_random_trigger(), gives = false;
    else if (IS("rrandom")) rprog_random_trigger(), gives = false;
    else if (IS("zdeath")) result = zprog_death_trigger(character(number_word()));
    else if (IS("zarena")) result = zprog_arena_trigger(character(number_word()));
    else if (IS("ztrack")) result = zprog_track_trigger(character(number_word()));
    else {
        fprintf(stderr, "programs: no trigger %s\n", name);
        exit(1);
    }
    changes('=');
    if (gives) printf("< %d\n", result);
    else printf("<\n");
}

/* ---- Histories ---- */

static void new_file(char kind, long number, char *file)
{
    int nr = -1;
    Function **functions = 0;
    Variable **constants = 0;
    void *of = 0;
    int type = 0;

    if (kind == 'm' || kind == 'o') {
        nr = kind == 'm' ? real_mobile(number) : real_object(number);
        struct index_data *index = kind == 'm' ? &mob_index[nr] : &obj_index[nr];
        functions = kind == 'm' ? &index->mobprogs2 : &index->objprogs2;
        constants = &index->global_vars;
        of = index;
        type = kind == 'm' ? 2 : 3;
    } else if (kind == 'r') {
        struct room_data *room = real_roomp(number);
        functions = &room->roomprogs2;
        constants = &room->global_vars;
        of = room;
        type = 4;
    } else {
        functions = &zone_table[number].zoneprogs2;
        constants = &zone_table[number].global_vars;
        of = &zone_table[number];
        type = 5;
    }
    TheFuncList = 0;
    TheVarList = 0;
    reads_a_file = true;
    GetMPFunctions(file, type, number, of, 0, 0);
    reads_a_file = false;
    *functions = TheFuncList;
    *constants = TheVarList;
    TheFuncList = 0;
    TheVarList = 0;
    scripts(kind == 'm' ? "mob" : kind == 'o' ? "object" : kind == 'r' ? "room" : "zone", number,
            *functions, *constants);
}

static void new_old_program(long number, const char *trigger, char *head, char *code)
{
    struct index_data *index = &mob_index[real_mobile(number)];
    MPROG_DATA *made;
    CREATE(made, MPROG_DATA, 1);
    for (int i = 0; i < 31 && !made->type; i++)
        if (!strcmp(mprog_type_to_name(1 << i), trigger)) made->type = 1 << i;
    made->arglist = head;
    made->comlist = code;
    made->next = index->mobprogs;
    index->mobprogs = made;
    index->progtypes |= made->type;
}

static struct char_data *new_player(char *name, long room, int sex, int level)
{
    struct char_data *ch;
    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ss_make(name);
    ch->player.short_descr = ss_make(name);
    ch->player.title = ss_make("is here");
    ch->player.sex = sex;
    ch->player.clss = CLASS_WARRIOR;
    ch->player.level[WARRIOR_LEVEL_IND] = ch->player.maxlevel = level;
    ch->race = RACE_HUMAN;
    ch->abilities.con = ch->abilities.intel = ch->abilities.wis = 12;
    ch->points.max_hit = 50;
    ch->points.hit = 40;
    ch->points.mana = 30;
    ch->specials.position = POSITION_STANDING;
    CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    array_insert(&character_list, ch);
    char_to_room(ch, room);
    return ch;
}

static void set_value(Variable *to, char *value)
{
    char *colon = strchr(value, ':');
    long number = atol(colon + 1);
    switch (*value) {
    case '0': to->SetData(number); break;
    case '1': to->SetData(bytes(colon + 1)); break;
    case '2': to->SetData(character(number)); break;
    case '3': to->SetData(item(number)); break;
    case '4': to->SetData(real_roomp(number)); break;
    }
}

/* As do_shift has it: what is theirs goes with them, and their own body waits elsewhere. */
static void goes_into(struct char_data *ch, struct char_data *shape)
{
    const long waits = 3;
    char names[200];

    snprintf(names, sizeof names, "%s %s", GET_IDENT(shape), GET_IDENT(ch));
    SwitchStuff(ch, shape);
    watched(waits);
    char_from_room(ch);
    char_to_room(ch, waits);
    push_character(ch, shape);
    shape->player.name = ss_make(names);
    shape->specials.mob_act = ACT_ISNPC;
    becomes_a_shape(shape);
}

static void set_field(struct char_data *ch, const char *what, char *value)
{
    long n = atol(value);
    if (!strcmp(what, "act")) ch->specials.mob_act = n;
    else if (!strcmp(what, "flags")) ch->specials.flags = n;
    else if (!strcmp(what, "aff")) AFF_FLAGS(ch) = n;
    else if (!strcmp(what, "aff2")) AFF2_FLAGS(ch) = n;
    else if (!strcmp(what, "pos")) GET_POS(ch) = n;
    else if (!strcmp(what, "hit")) GET_HIT(ch) = n;
    else if (!strcmp(what, "mana")) GET_MANA(ch) = n;
    else if (!strcmp(what, "exp")) GET_EXP(ch) = n;
    else if (!strcmp(what, "home")) GET_HOME(ch) = n;
    else if (!strcmp(what, "gold")) GET_GOLD(ch) = n;
    else if (!strcmp(what, "align")) ch->specials.alignment = n;
    else if (!strcmp(what, "class")) ch->player.clss = n;
    else if (!strcmp(what, "sex")) ch->player.sex = n;
    else if (!strcmp(what, "trust")) ch->player.trust = n;
    else if (!strcmp(what, "mpstate")) ch->player.mpstate = n;
    else if (!strcmp(what, "qnum")) ch->player.qnum = n;
    else if (!strcmp(what, "fighting")) ch->specials.fighting = character(n);
    else if (!strcmp(what, "master")) now_follows(ch, character(n));
    else if (!strcmp(what, "hates")) {
        ch->hatefield |= HATE_RACE;
        ch->hates.race = n;
    }
    else if (!strcmp(what, "hunting"))
        ch->hunt_info = n ? (struct track_path *)calloc(1, sizeof(struct track_path)) : 0;
    else if (!strcmp(what, "short")) ch->player.short_descr = ss_make(bytes(value));
    else if (!strcmp(what, "shape")) goes_into(ch, character(n));
    else {
        fprintf(stderr, "programs: no field %s\n", what);
        exit(1);
    }
}

static void request(char *line)
{
    const char *what = strtok_r(line, " \n", &rest_of_line);

    if (!strcmp(what, "begin")) {
        draws = strtoul(word(), 0, 10);
        draw(1);
        init_mm();
    } else if (!strcmp(what, "program")) {
        char kind = *word();
        long number = number_word();
        new_file(kind, number, bytes(word()));
    } else if (!strcmp(what, "bare")) {
        struct index_data *index = &mob_index[real_mobile(number_word())];
        index->mobprogs = 0;
        index->progtypes = 0;
        index->mobprogs2 = 0;
        index->global_vars = 0;
    } else if (!strcmp(what, "old")) {
        long number = number_word();
        const char *trigger = word();
        char *head = bytes(word());
        new_old_program(number, trigger, head, bytes(word()));
    } else if (!strcmp(what, "mob")) {
        struct char_data *ch = make_mobile(real_mobile(number_word()), REAL);
        long room = number_word();
        meet('c', ch);
        watched(room);
        char_to_room(ch, room);
    } else if (!strcmp(what, "player")) {
        char *name = bytes(word());
        long room = number_word();
        watched(room);
        int sex = number_word();
        meet('c', new_player(name, room, sex, number_word()));
    } else if (!strcmp(what, "item")) {
        struct obj_data *obj = make_object(real_object(number_word()), REAL);
        const char *where = word();
        long there = number_word();
        meet('i', obj);
        if (!strcmp(where, "room")) watched(there), obj_to_room(obj, there);
        else if (!strcmp(where, "held")) obj_to_char(obj, character(there));
        else if (!strcmp(where, "inside")) obj_to_obj(obj, item(there));
        else {
            struct char_data *ch = character(there);
            int place = number_word();
            ch->equipment[place] = obj;
            obj->equipped_by = ch;
            obj->eq_pos = place;
        }
    } else if (!strcmp(what, "names")) {
        struct obj_data *obj = item(number_word());
        obj->name = ss_make(bytes(word()));
    } else if (!strcmp(what, "set")) {
        struct char_data *ch = character(number_word());
        const char *field = word();
        set_field(ch, field, word());
    } else if (!strcmp(what, "var")) {
        char kind = *word();
        long which_one = number_word();
        Variable **first = kind == 'c' ? &character(which_one)->player.vars
                           : kind == 'i' ? &item(which_one)->vars : &watched(which_one)->vars;
        Variable *made = new Variable;
        made->SetName(bytes(word()));
        set_value(made, word());
        made->next = *first;
        *first = made;
    } else if (!strcmp(what, "watch")) watched(number_word());
    else if (!strcmp(what, "time")) {
        time_info.hours = number_word();
        time_info.day = number_word();
        time_info.month = number_word();
        time_info.year = number_word();
    }
    else if (!strcmp(what, "pulse")) pulse = number_word();
    else if (!strcmp(what, "when")) {
        happenings[all_happenings].at = number_word();
        happenings[all_happenings++].line = strdup(rest_of_line);
    } else if (!strcmp(what, "fire")) {
        changes('!');
        fire();
    } else {
        fprintf(stderr, "programs: %s?\n", what);
        exit(1);
    }
}

static void tables(void)
{
    programs();
    for (room_num n = 0; n < WORLD_SIZE; n++)
        if (struct room_data *room = real_roomp(n)) {
            printf("room\t%ld\t%d\t%lu\t", n, room->zone, (unsigned long)room->room_flags);
            put(room->name);
            putchar('\t');
            for (int i = 0; i < NUM_OF_DIRS; i++)
                if (room->dir_option[i])
                    printf("%d:%ld,", i, (long)room->dir_option[i]->to_room);
            putchar('\n');
        }
    for (int i = 0; i <= top_of_mobt; i++) {
        printf("mob\t%d\t%d\t", i, mob_index[i].virt);
        put(mob_index[i].name);
        putchar('\n');
    }
    for (int i = 0; i <= top_of_objt; i++) {
        printf("object\t%d\t%d\t", i, obj_index[i].virt);
        put(obj_index[i].name);
        putchar('\n');
    }
    for (int i = 0; i <= top_of_zone_table; i++) {
        printf("zone\t%d\t%ld\t", i, (long)zone_table[i].top);
        put(zone_table[i].name);
        putchar('\n');
    }
    printf("ready\n");
}

/* A history can have a file with programs in one line. */
static char line[1 << 20];

int main()
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    boot_programs();
    tables();
    fflush(stdout);

    /* The child gets a history as a whole, so that this process reads on behind it. */
    char *history = (char *)malloc(1 << 24);
    size_t used = 0;
    while (fgets(line, sizeof line, stdin)) {
        if (strcmp(line, "end\n")) {
            strcpy(history + used, line);
            used += strlen(line);
            continue;
        }
        pid_t child = fork();
        if (!child) {
            /* of its own time, however busy the machine is */
            struct rlimit most = {60, 60};
            setrlimit(RLIMIT_CPU, &most);
            meet('w', &known);
            char *next = history;
            history[used] = 0;
            while (*next) {
                char *one = next;
                next = strchr(next, '\n');
                *next++ = 0;
                char *copy = strdup(one);
                request(copy);
                free(copy);
            }
            printf("over\n");
            fflush(stdout);
            _exit(0);
        }
        int status;
        waitpid(child, &status, 0);
        if (!WIFEXITED(status) || WEXITSTATUS(status))
            printf("\ndied %d\n", WIFSIGNALED(status) ? WTERMSIG(status) : -WEXITSTATUS(status));
        fflush(stdout);
        used = 0;
    }
    return 0;
}
