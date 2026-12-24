/* How somebody walks in the C++ server, without the rest of the game: this program has the server's
 * own act.move.c and gmcp.c, and is linked with its other objects (compile::driver). What
 * act.move.c calls in other parts of the server is replaced by functions that say so, and that
 * answer what they were told to: special procedures, traps, programs, saving throws, `look`, and
 * all that writes to a player.
 *
 * Its input is a request on each line, with numbers. Rooms and characters count from 0.
 *
 *   new                     start again, with nothing there
 *   room FLAGS SECTOR ZONE LIMIT NIGHT NAME       NAME is a number, which rooms can share
 *   exit ROOM DIRECTION TO INFO [KEYWORD...]      TO -1 leads nowhere, -2 to a room that is not there
 *   character ROOM          a player, standing. They come after those who are there
 *   be C WHAT VALUE         as be() has it
 *   follow C LEADER, mount C MOUNT
 *   then N go C ROOM        what comes of the event number N, from 0: a program may move somebody,
 *   then N gone C           or end them
 *   move C NUMBER           do_move, with the number of a command from 1. Answers with everything
 *                           that happened and that is so then, as JSON on a line
 *   mazes                   gmcp_boot, and the rooms that it finds in mazes
 *   sees                    who sees whom, and who sees the room that they are in; as JSON */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "casino.h"
#include "constants.h"
#include "find.h"
#include "handler.h"
#include "interpreter.h"
#include "mobprog2.h"
#include "multiclass.h"
#include "proto.h"
#include "race.h"
#include "spell_util.h"
#include "spells.h"
#include "statistic.h"
#include "track.h"
#include "trap.h"
#include "util_str.h"
#include "utility.h"

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_gmcp
#define special_affect_type special_affect_type_for_gmcp
#define specialaffects specialaffects_for_gmcp
#define end end_of_message
#include "gmcp.c"
#undef end
#undef ban_list_element
#undef special_affect_type
#undef specialaffects

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern struct zone_data *zone_table;
extern array_t character_list, object_list;

enum { MOST = 1024, FIRST_ROOM = 3001 };

static int rooms, characters, events, effects;
static struct char_data *who[MOST];
static struct { int after; bool gone; int who; long room; } effect[MOST];
/* What the character is told to do, or has done to them. */
static struct { long special, trap, saves, rides, stumbles; } fate[MOST];

/* -1 is none. */
static int character(struct char_data *ch)
{
    for (int i = 0; i < characters; i++)
        if (ch && who[i] == ch) return i;
    return -1;
}

static void put_text(const char *text)
{
    putchar('"');
    for (; *text; text++) printf("%02x", (unsigned char)*text);
    putchar('"');
}

/* ---- What happens ---- */

static void leave_the_world(struct char_data *ch)
{
    int n = character(ch);
    if (n < 0) return;
    /* Nobody is connected: what becomes of a connection is not asked here. */
    ch->desc = 0;
    ch->hunt_info = 0;
    extract_char(ch);
    who[n] = 0;
}

/* An event has its name, who it is about, and more. What comes of it is done when it is told. */
static void event(const char *name, struct char_data *ch, const char *more = 0)
{
    printf(events ? ",[\"%s\",%d" : "[\"%s\",%d", name, character(ch));
    if (more) {
        putchar(',');
        put_text(more);
    }
}

static void done(void)
{
    putchar(']');
    for (int i = 0; i < effects; i++) {
        struct char_data *ch = who[effect[i].who];
        if (effect[i].after != events || !ch) continue;
        if (effect[i].gone) leave_the_world(ch);
        else {
            if (ch->in_room != NOWHERE) char_from_room(ch);
            char_to_room(ch, FIRST_ROOM + effect[i].room);
        }
    }
    events++;
}

static int asked(const char *name, struct char_data *ch, int number, long answer)
{
    event(name, ch);
    printf(",%d", number);
    done();
    return answer;
}

static int asked_special(struct char_data *ch, int cmd, char *)
{
    return asked("special", ch, cmd, fate[character(ch)].special);
}

static int asked_trap(struct char_data *ch, int dir)
{
    return asked("trap", ch, dir + 1, fate[character(ch)].trap);
}

static bool asked_save(struct char_data *ch, int type, int modifier)
{
    if (type != SAVING_PARA || modifier) abort();
    return asked("save", ch, 0, fate[character(ch)].saves);
}

static int asked_ride(struct char_data *ch, int modifier)
{
    return asked("ride", ch, modifier, fate[character(ch)].rides);
}

/* Only somebody drunk needs a random number, and they are the one who moves. */
static struct char_data *mover;
static int asked_number(int from, int to)
{
    if (from != 1 || to != 4) abort();
    return asked("stumble", mover, 0, fate[character(mover)].stumbles);
}

static void told_fall(struct char_data *ch, struct char_data *mount)
{
    event("fall", ch);
    printf(",%d", character(mount));
    done();
}

static void told_look(struct char_data *ch, char *, int) { event("look", ch); done(); }
/* WAIT_STATE asks for this first, but of no god. Whose the line is that waits is not asked here. */
static int told_wait(struct char_data *ch, int cycle) { return asked("wait", ch, cycle, 1); }
static struct char_data *themselves(struct char_data *ch) { return ch; }
static void told_entry(struct char_data *ch) { event("entry", ch); done(); }
static void told_entry2(struct char_data *ch) { event("entry2", ch); done(); }
static void told_greet(struct char_data *ch) { event("greet", ch); done(); }
static void told_greet2(struct char_data *ch) { event("greet2", ch); done(); }

/* The rider dies with the mount, and it with them. */
static void told_death(struct char_data *ch)
{
    struct char_data *mount = MOUNTED(ch), *rider = RIDDEN(ch);
    event("death", ch);
    done();
    leave_the_world(mount);
    leave_the_world(rider);
    leave_the_world(ch);
}

static void told(const char *text, struct char_data *ch) { event("tell", ch, text); done(); }

static void told_act(const char *text, int hide, struct char_data *ch, struct obj_data *,
                     const void *other, int to)
{
    if (to != TO_ROOM && to != TO_CHAR) abort();
    event("act", ch, text);
    printf(",%s,%d,\"%s\"", hide ? "true" : "false", character((struct char_data *)other),
           to == TO_ROOM ? "room" : "actor");
    done();
}

/* ---- The file itself ---- */

#define mob_wait_state told_wait
#define charm_master themselves
#define special asked_special
#define CheckForMoveTrap asked_trap
#define saves_spell asked_save
#define RideCheck asked_ride
#define number_range asked_number
#define FallOffMount told_fall
#define do_look told_look
#define do_death_trap told_death
#define mprog_entry_trigger told_entry
#define mprog_entry_trigger2 told_entry2
#define mprog_greet_trigger told_greet
#define mprog_greet_trigger2 told_greet2
#define send_to_char told
#define send_to_char_formatted told
#define act told_act
#define ban_list_element ban_list_element_for_moving
#define special_affect_type special_affect_type_for_moving
#define specialaffects specialaffects_for_moving
#define attack_hit_type attack_hit_type_for_moving
#include "act.move.c"
#undef act
#undef special

/* ---- What there is ---- */

static void everything(void)
{
    static struct message message;
    static const struct { const char *name; int spell; } spells[] = {
        { "web", SPELL_WEB }, { "shield", SKILL_SPELL_SHIELD }, { "camouflage", SPELL_CAMOUFLAGE },
    };

    printf("\"people\":[");
    for (int r = 0; r < rooms; r++) {
        int length = 0;
        printf(r ? ",[" : "[");
        for (struct char_data *ch = room_db[FIRST_ROOM + r]->people; ch; ch = ch->next_in_room)
            printf(length++ ? ",%d" : "%d", character(ch));
        putchar(']');
    }
    printf("],\"characters\":[");
    for (int c = 0; c < characters; c++) {
        struct char_data *ch = who[c];
        if (c) putchar(',');
        if (!ch) {
            printf("null");
            continue;
        }
        printf("{\"leader\":%d,\"mount\":%d,\"rider\":%d,\"position\":%d,\"moves\":%d,"
               "\"affected\":%lu,\"effects\":[", character(ch->master), character(MOUNTED(ch)),
               character(RIDDEN(ch)), GET_POS(ch), GET_MOVE(ch), AFF_FLAGS(ch));
        int length = 0;
        for (int i = 0; i < 3; i++)
            if (affected_by_spell(ch, spells[i].spell))
                printf(length++ ? ",\"%s\"" : "\"%s\"", spells[i].name);
        room_info(&message, ch);
        /* without IAC SB GMCP and IAC SE */
        message.text[message.length - 2] = 0;
        printf("],\"map\":");
        put_text((char *)message.text + 3);
        putchar('}');
    }
    printf("]}\n");
}

static void sights(void)
{
    printf("{\"sees\":[");
    for (int a = 0; a < characters; a++)
        for (int b = 0; b < characters; b++)
            printf(a || b ? ",%d" : "%d", CAN_SEE(who[a], who[b]) != 0);
    printf("],\"room\":[");
    for (int a = 0; a < characters; a++)
        printf(a ? ",%d" : "%d", sees_room(who[a], real_roomp(who[a]->in_room)) != 0);
    printf("]}\n");
}

/* ---- The requests ---- */

static long number(void)
{
    char *word = strtok(0, " \n");
    if (!word) {
        fprintf(stderr, "a number is missing\n");
        exit(2);
    }
    return atol(word);
}

static void start_again(void)
{
    /* Nothing of the last time is given back. */
    character_list.first = character_list.last = 0;
    for (int r = 0; r < rooms; r++) room_db[FIRST_ROOM + r] = 0;
    rooms = characters = effects = maze_count = 0;
    memset(fate, 0, sizeof fate);
    top_of_world = FIRST_ROOM + MOST;
}

static void new_room(void)
{
    static char name[MOST][32];
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = FIRST_ROOM + rooms;
    rp->name = name[rooms];
    rp->room_flags = number();
    rp->sector_type = number();
    rp->zone = number();
    rp->moblim = number();
    rp->dark = number();
    sprintf(name[rooms], "Room %ld", number());
    room_db[FIRST_ROOM + rooms++] = rp;
}

static void new_exit(void)
{
    struct room_direction_data *exit;
    CREATE(exit, struct room_direction_data, 1);
    struct room_data *rp = room_db[FIRST_ROOM + number()];
    rp->dir_option[number()] = exit;
    long to = number();
    exit->to_room = to == -1 ? NOWHERE : to == -2 ? 2 : FIRST_ROOM + to;
    exit->exit_info = number();
    char *keyword = strtok(0, "\n");
    exit->keyword = keyword ? strdup(keyword) : 0;
}

static void new_character(void)
{
    struct char_data *ch;
    char name[16];

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    sprintf(name, "Body%d", characters);
    ch->player.name = ss_make(name);
    ch->player.short_descr = ss_make(name);
    ch->nr = -1;
    ch->abilities.str = ch->abilities.dex = 12;
    GET_RACE(ch) = RACE_HUMAN;
    GET_HIT(ch) = ch->points.max_hit = 100;
    GET_POS(ch) = POSITION_STANDING;
    array_insert(&character_list, ch);
    who[characters++] = ch;
    char_to_room(ch, FIRST_ROOM + number());
}

static void carry(struct char_data *ch, int type)
{
    struct obj_data *obj;
    CREATE(obj, struct obj_data, 1);
    obj->item_number = -1;
    obj->in_room = NOWHERE;
    obj->obj_flags.type_flag = type;
    array_insert(&object_list, obj);
    obj_to_char(obj, ch);
}

static void affect(struct char_data *ch, int spell)
{
    struct affected_type af;
    memset(&af, 0, sizeof af);
    af.type = spell;
    af.duration = 10;
    affect_to_char(ch, &af);
}

static void be(void)
{
    static struct descriptor_data line;
    static struct track_path path;
    int n = number();
    struct char_data *ch = who[n];
    char *what = strtok(0, " \n");
    long value = number();

    if (!strcmp(what, "body")) ch->specials.mob_act = value;         /* ACT_* */
    else if (!strcmp(what, "flags")) ch->specials.flags = value;     /* PLR_* */
    else if (!strcmp(what, "affected")) AFF_FLAGS(ch) = value;       /* AFF_* */
    else if (!strcmp(what, "trust")) ch->player.trust = value;
    else if (!strcmp(what, "all_seeing")) ch->player.godinfo.cmdset = value ? GCMD_HIGH : 0;
    else if (!strcmp(what, "invisible")) ch->invis_level = value;
    else if (!strcmp(what, "sees")) ch->specials.see_invis_level = value;
    else if (!strcmp(what, "classes")) {                             /* CLASS_* */
        ch->player.clss = value;
        for (int i = 0; i <= MAX_LEVEL_IND; i++) ch->player.level[i] = value >> i & 1;
    }
    else if (!strcmp(what, "level")) ch->player.maxlevel = value;
    else if (!strcmp(what, "position")) GET_POS(ch) = value;
    else if (!strcmp(what, "moves")) GET_MOVE(ch) = value;
    else if (!strcmp(what, "drunk")) GET_COND(ch, DRUNK) = value;
    else if (!strcmp(what, "attackers")) ch->attackers = value;
    else if (!strcmp(what, "kind")) ch->nr = value;
    else if (!strcmp(what, "name")) {
        char name[16];
        sprintf(name, "Body%ld", value);
        ch->player.name = ss_make(name);
    }
    else if (!strcmp(what, "hunting")) ch->hunt_info = value ? &path : 0;
    else if (!strcmp(what, "connected")) ch->desc = value ? &line : 0;
    else if (!strcmp(what, "effect"))
        affect(ch, value == 0 ? SPELL_WEB : value == 1 ? SKILL_SPELL_SHIELD
               : value == 2 ? SPELL_CAMOUFLAGE : SKILL_CHAMELEON);
    else if (!strcmp(what, "carries")) carry(ch, value);             /* ITEM_* */
    else if (!strcmp(what, "special")) fate[n].special = value;
    else if (!strcmp(what, "trap")) fate[n].trap = value;
    else if (!strcmp(what, "saves")) fate[n].saves = value;
    else if (!strcmp(what, "rides")) fate[n].rides = value;
    else if (!strcmp(what, "stumbles")) fate[n].stumbles = value;
    else {
        fprintf(stderr, "nobody can be %s\n", what);
        exit(2);
    }
}

static bool obey(char *kind)
{
    if (!strcmp(kind, "new")) start_again();
    else if (!strcmp(kind, "room")) new_room();
    else if (!strcmp(kind, "exit")) new_exit();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "be")) be();
    else if (!strcmp(kind, "follow")) {
        struct char_data *ch = who[number()];
        add_follower(ch, who[number()], 1);
    } else if (!strcmp(kind, "mount")) {
        struct char_data *ch = who[number()];
        MOUNTED(ch) = who[number()];
        RIDDEN(MOUNTED(ch)) = ch;
    } else if (!strcmp(kind, "then")) {
        effect[effects].after = number();
        effect[effects].gone = !strcmp(strtok(0, " \n"), "gone");
        effect[effects].who = number();
        effect[effects].room = effect[effects].gone ? 0 : number();
        effects++;
    } else if (!strcmp(kind, "move")) {
        mover = who[number()];
        int command = number();
        events = 0;
        printf("{\"events\":[");
        do_move(mover, "", command);
        printf("],");
        everything();
        effects = 0;
    } else if (!strcmp(kind, "mazes")) {
        gmcp_boot();
        printf("[");
        for (int i = 0; i < maze_count; i++)
            printf(i ? ",%ld" : "%ld", maze_rooms[i] - FIRST_ROOM);
        printf("]\n");
    } else if (!strcmp(kind, "sees")) sights();
    else return false;
    return true;
}

int main(void)
{
    char *request = 0;
    size_t size = 0;

    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    CREATE(mob_index, struct index_data, 100);
    CREATE(obj_index, struct index_data, 2);
    top_of_mobt = 99;
    top_of_objt = 1;
    CREATE(zone_table, struct zone_data, 4);
    top_of_zone_table = 3;
    for (int i = 0; i < 4; i++) zone_table[i].name = strdup("A zone");

    while (getline(&request, &size, stdin) > 0) {
        char *kind = strtok(request, " \n");
        if (!kind || !obey(kind)) {
            fprintf(stderr, "no such request: %s\n", kind ? kind : "");
            return 2;
        }
        if (rooms == MOST || characters == MOST || effects == MOST) return 3;
        fflush(stdout);
    }
    return 0;
}
