/* How somebody walks in the C++ server, without the rest of the game: this program has the server's
 * own act.move.c and gmcp.c, and is linked with its other objects (compile::driver). What
 * act.move.c calls in other parts of the server is replaced by functions that say so, and that
 * answer what they were told to: special procedures, traps, programs, saving throws and `look`. What
 * is written to a player goes through the server's comm.c, and comes out as an event for whoever
 * reads it.
 *
 * Its input is a request on each line, with numbers. Rooms and characters count from 0.
 *
 *   new                     start again, with nothing there
 *   sky SUN SKY MONTH       the light of the sky, weather and season
 *   room FLAGS SECTOR ZONE LIMIT NIGHT NAME       NAME is a number, which rooms can share
 *   exit ROOM DIRECTION TO INFO KEY [KEYWORD...]  TO -1 leads nowhere, -2 to a room that is not there
 *   character ROOM          a player, standing. They come after those who are there
 *   be C WHAT VALUE         as be() has it
 *   fight C OTHER           C strikes at the other one, and is up for it; hold C: they hold that one
 *   follow C LEADER, mount C MOUNT       `be C rides 1` before it: they stay on when it goes its own way,
 *                           as they know how to in 101 percent and no draw is higher. With 0 they fall
 *   thing WHERE N NUMBER TYPE FLAGS KEY NAMES...  carried by or held by character N, or on the floor of
 *                           room N; NUMBER is that of its kind or -1, FLAGS are CONT_*
 *   swept ZONE              nothing is in this zone, and it waits for a player (swap_out_zone)
 *   then N go C ROOM        what comes of the event number N, from 0: a program may move somebody,
 *   then N gone C           or end them
 *   move C NUMBER           do_move, with the number of a command from 1. Answers with everything
 *                           that happened and that is so then, as JSON on a line
 *   retreat C DRAW [ARGUMENT]  do_retreat, which draws this number, with the same answer as `move`
 *   run C [ARGUMENT]        do_run, with the same answer
 *   do C WHAT [ARGUMENT...]  do_open, do_close, do_lock or do_unlock. Answers with what was read, and with
 *                           the state of every exit and of every thing
 *   unplaced                complete GMCP output for a player who has yet to reach a room
 *   mazes                   gmcp_boot, and the rooms that it finds in mazes
 *   sees                    who sees whom, the room that they are in, and there a thing and an
 *                           invisible one; as JSON */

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
extern FILE *stat_file;

enum { MOST = 16384, FIRST_ROOM = 3001 };

static int rooms, characters, things, events, effects;
static struct obj_data *what_is_there[MOST];
static struct char_data *who[MOST];
static struct { int after; bool gone; int who; long room; } effect[MOST];
/* What the character is told to do, or has done to them. */
static struct { long special, trap, saves, stumbles; } fate[MOST];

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

/* What is said when somebody begins to follow or ends is not part of the walk. */
static void nobody_reads_it(void)
{
    char text[MAX_STRING_LENGTH];
    for (int i = 0; i < characters; i++)
        while (who[i] && who[i]->desc && get_from_q(&who[i]->desc->output, text, sizeof text)) {}
}

static void leave_the_world(struct char_data *ch)
{
    int n = character(ch);
    if (n < 0) return;
    /* Nobody is connected: what becomes of a connection is not asked here. */
    ch->desc = 0;
    ch->hunt_info = 0;
    extract_char(ch);
    who[n] = 0;
    nobody_reads_it();
}

/* What a program does by itself is not part of the walk, and wakes no zone here. */
static bool by_program;
/* Where each was when the walk began. */
static long began[MOST];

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
            by_program = true;
            if (ch->in_room != NOWHERE) char_from_room(ch);
            char_to_room(ch, FIRST_ROOM + effect[i].room);
            by_program = false;
        }
    }
    events++;
}

static void told_reset(int zone, int)
{
    zone_table[zone].swapped = 0;
    if (by_program) return;
    int there = 0;
    for (int i = 0; i < characters; i++) {
        long room = who[i] ? who[i]->in_room : NOWHERE;
        there += room != NOWHERE && room != began[i] && real_roomp(room)->zone == zone;
    }
    event("wake", 0);
    printf(",%d,%d]", zone, there);
    events++; /* and nothing comes of it: somebody is between two rooms */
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

static struct char_data *mover;

/* The server's own. Its draw is the highest here or it does not matter: see `be C rides`. */
static int asked_ride(struct char_data *ch, int modifier)
{
    if (ch->skills) {
        event("draw", mover);
        done();
    }
    return RideCheck(ch, modifier);
}

/* Only somebody drunk needs one of these, and they are the one who moves. */
static int asked_number(int from, int to)
{
    if (from != 1 || to != 4) abort();
    return asked("stumble", mover, 0, fate[character(mover)].stumbles);
}

/* What number() of util_str.c gives whoever retreats, once. */
static long draw;
static int drawn(int from, int to)
{
    if (from != 1 || to != 101 || !draw) abort();
    event("draw", mover);
    done();
    int number = draw;
    draw = 0;
    return number;
}

static void told_look(struct char_data *ch, char *, int) { event("look", ch); done(); }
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

/* The server's comm.c has written it for them, and they read it at once. */
static void read_by(struct char_data *ch)
{
    char text[MAX_STRING_LENGTH];
    while (ch->desc && get_from_q(&ch->desc->output, text, sizeof text)) {
        event("tell", ch, text);
        done();
    }
}

static void told(const char *text, struct char_data *ch)
{
    send_to_char(text, ch);
    read_by(ch);
}

static void told_in_color(const char *text, struct char_data *ch)
{
    send_to_char_formatted(text, ch);
    read_by(ch);
}

static void read_by_all(struct char_data *ch)
{
    read_by(ch);
    struct room_data *room = real_roomp(ch->in_room);
    /* Whoever has died on the way is nowhere, and gods read in the log that they act there. */
    if (!room) return nobody_reads_it();
    for (ch = room->people; ch; ch = ch->next_in_room) read_by(ch);
}

/* The server's own. The others read of it first, then the mount and then the rider. */
static void told_fall(struct char_data *ch, struct char_data *mount)
{
    FallOffMount(ch, mount);
    for (struct char_data *one = real_roomp(ch->in_room)->people; one; one = one->next_in_room)
        if (one != ch && one != mount) read_by(one);
    read_by(mount);
    read_by(ch);
}

static void told_room(const char *text, int room)
{
    send_to_room(text, room);
    for (struct char_data *ch = real_roomp(room)->people; ch; ch = ch->next_in_room) read_by(ch);
}

static void told_room_in_color(const char *text, int room)
{
    send_to_room_formatted(text, room);
    for (struct char_data *ch = real_roomp(room)->people; ch; ch = ch->next_in_room) read_by(ch);
}

static void told_act(const char *text, int hide, struct char_data *ch, struct obj_data *obj,
                     const act_other &other, int to)
{
    act(text, hide, ch, obj, other, to);
    read_by_all(ch);
}

void hide_test(struct char_data *ch, int cmd);     /* interpreter.c */
static void told_hide_test(struct char_data *ch, int cmd)
{
    hide_test(ch, cmd);
    read_by_all(ch);
}

/* Some magic of what they wear has faded, because of whoever comes into the room. That is not the
 * end of it, so nothing comes of what they read. */
static void told_fading(const char *text, int hide, struct char_data *ch, struct obj_data *obj,
                        const act_other &other, int to)
{
    char fades[MAX_STRING_LENGTH];
    if (by_program) return;
    act(text, hide, ch, obj, other, to);
    while (ch->desc && get_from_q(&ch->desc->output, fades, sizeof fades)) {
        event("tell", ch, fades);
        putchar(']');
        events++;
    }
}

/* ---- The files themselves ---- */

/* For char_to_room. */
#define reset_zone told_reset
#define act told_fading
#define ban_list_element ban_list_element_for_relations
#define special_affect_type special_affect_type_for_relations
#define specialaffects specialaffects_for_relations
#define attack_hit_type attack_hit_type_for_relations
#include "db.relate.c"
#undef reset_zone
#undef act
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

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
#define send_to_char_formatted told_in_color
#define act told_act
#define send_to_room told_room
#define send_to_room_formatted told_room_in_color
#define hide_test told_hide_test
#define ban_list_element ban_list_element_for_moving
#define special_affect_type special_affect_type_for_moving
#define specialaffects specialaffects_for_moving
#define attack_hit_type attack_hit_type_for_moving
#include "act.move.c"
#undef special
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

void stop_opponents(struct char_data *ch, int room);     /* fight.c */
static void told_peace(struct char_data *ch, int room)
{
    stop_opponents(ch, room);
    for (struct char_data *one = real_roomp(room)->people; one; one = one->next_in_room) read_by(one);
}

#define number(from, to) drawn(from, to)
#define stop_opponents told_peace
#define file_log(text, file) ((void)0)
#define ban_list_element ban_list_element_for_skills
#define special_affect_type special_affect_type_for_skills
#define specialaffects specialaffects_for_skills
#define attack_hit_type attack_hit_type_for_skills
#include "skills.c"
#undef number
#undef stop_opponents
#undef file_log
#undef send_to_room
#undef send_to_room_formatted
#undef act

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
        /* A monster with a line is one that a god has borrowed, whom there is nobody for here. */
        int waits = !IS_PC(ch) ? ch->fight_delay : ch->desc ? ch->desc->wait : 0;
        printf("{\"leader\":%d,\"mount\":%d,\"rider\":%d,\"fights\":%d,\"position\":%d,\"moves\":%d,"
               "\"waits\":%d,\"affected\":%lu,\"effects\":[", character(ch->master),
               character(MOUNTED(ch)), character(RIDDEN(ch)), character(ch->specials.fighting), GET_POS(ch), GET_MOVE(ch), waits,
               AFF_FLAGS(ch));
        int length = 0;
        for (int i = 0; i < 3; i++)
            if (affected_by_spell(ch, spells[i].spell))
                printf(length++ ? ",\"%s\"" : "\"%s\"", spells[i].name);
        room_info(&message, ch);
        /* without IAC SB GMCP and IAC SE */
        message.text[message.length - 2] = 0;
        printf("],\"hit\":%d,\"max_hit\":%d,\"map\":", GET_HIT(ch), ch->points.max_hit);
        put_text((char *)message.text + 3);
        putchar('}');
    }
    printf("]}\n");
}

/* One connection, from the offer to two pulses in the game. The second update
 * has no new information. A death outside any room has no notice either. */
static void unplaced(void)
{
    struct descriptor_data d = {};
    struct char_data ch;
    char take[] = { (char)T_IAC, (char)T_DO, (char)TELOPT_GMCP };
    int ends[2];
    if (pipe(ends)) exit(3);
    clear_char(&ch);
    ch.player.name = ss_make("Walker");
    ch.player.time.birth = time(0);
    GET_HIT(&ch) = 100;
    ch.desc = &d;
    d.character = &ch;
    d.connected = CON_PLYNG;
    d.descriptor = ends[1];
    gmcp_offer(&d);
    if (gmcp_filter(&d, take, sizeof take) || gmcp_update(&d) || gmcp_update(&d)) exit(4);
    gmcp_died(&ch);
    close(ends[1]);
    putchar('"');
    unsigned char bytes[256];
    ssize_t n;
    while ((n = read(ends[0], bytes, sizeof bytes)) > 0) {
        for (int i = 0; i < n; ++i) printf("%02x", bytes[i]);
    }
    if (n < 0) exit(5);
    close(ends[0]);
    puts("\"");
    ss_free(ch.player.name);
}

static void sights(void)
{
    static struct obj_data things[2]; /* the second is invisible */

    things[1].obj_flags.extra_flags = ITEM_INVISIBLE;
    printf("{\"sees\":[");
    for (int a = 0; a < characters; a++)
        for (int b = 0; b < characters; b++)
            printf(a || b ? ",%d" : "%d", CAN_SEE(who[a], who[b]) != 0);
    printf("],\"room\":[");
    for (int a = 0; a < characters; a++)
        printf(a ? ",%d" : "%d", sees_room(who[a], real_roomp(who[a]->in_room)) != 0);
    printf("],\"things\":[");
    for (int a = 0; a < characters; a++)
        for (int i = 0; i < 2; i++)
            printf(a || i ? ",%d" : "%d", CAN_SEE_OBJ(who[a], &things[i]) != 0);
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

extern struct char_data *combat_list; /* fight.c */

static void start_again(void)
{
    combat_list = 0;
    /* Nothing of the last time is given back. */
    character_list.first = character_list.last = 0;
    for (int r = 0; r < rooms; r++) room_db[FIRST_ROOM + r] = 0;
    rooms = characters = things = effects = maze_count = 0;
    memset(fate, 0, sizeof fate);
    for (int i = 0; i <= top_of_zone_table; i++) zone_table[i].swapped = 0;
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
    exit->key = number();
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
    if (characters >= 5) sprintf(name, "$CrBody%d$CN", characters);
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

/* A ring that gives them one of AFF_*. */
static void wear(struct char_data *ch, long flag)
{
    struct obj_data *obj;
    CREATE(obj, struct obj_data, 1);
    obj->item_number = -1;
    obj->in_room = NOWHERE;
    obj->short_description = ss_make("a ring");
    obj->affected[0].location = APPLY_SPELL;
    obj->affected[0].modifier = flag;
    array_insert(&object_list, obj);
    raw_equip(ch, obj, WEAR_FINGER_R);
}

static void new_thing(void)
{
    char *where = strtok(0, " \n");
    int n = number();
    struct obj_data *obj;
    CREATE(obj, struct obj_data, 1);
    obj->in_room = NOWHERE;
    obj->eq_pos = -1;
    obj->item_number = number();
    obj->obj_flags.type_flag = number();
    obj->obj_flags.value[1] = number();
    obj->obj_flags.value[2] = number();
    char *names = strtok(0, "\n");
    obj->name = ss_make(names);
    obj->short_description = ss_make(names);
    array_insert(&object_list, obj);
    if (!strcmp(where, "carried")) obj_to_char(obj, who[n]);
    else if (!strcmp(where, "held")) raw_equip(who[n], obj, HOLD);
    else obj_to_room(obj, FIRST_ROOM + n);
    what_is_there[things++] = obj;
}

static void work(void)
{
    static const struct { const char *name; void (*command)(struct char_data *, char *, int); } all[] = {
        { "open", do_open }, { "close", do_close }, { "lock", do_lock }, { "unlock", do_unlock },
    };
    struct char_data *ch = who[number()];
    char nothing[] = "", *what = strtok(0, " \n"), *argument = strtok(0, "\n");

    events = 0;
    printf("{\"events\":[");
    for (int i = 0; i < 4; i++)
        if (!strcmp(what, all[i].name)) all[i].command(ch, argument ? argument : nothing, 0);
    printf("],\"doors\":[");
    for (int r = 0; r < rooms; r++)
        for (int way = 0; way < 6; way++) {
            struct room_direction_data *exit = room_db[FIRST_ROOM + r]->dir_option[way];
            printf(r || way ? ",%d" : "%d", exit ? exit->exit_info : -1);
        }
    printf("],\"things\":[");
    for (int i = 0; i < things; i++)
        printf(i ? ",%d" : "%d", (int)what_is_there[i]->obj_flags.value[1]);
    printf("]}\n");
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
    static struct descriptor_data lines[MOST];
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
    }
    else if (!strcmp(what, "level")) {
        /* The same in each of their classes. Who has none is a warrior. */
        int classes = ch->player.clss ? ch->player.clss : 1 << WARRIOR_LEVEL_IND;
        ch->player.maxlevel = value;
        for (int i = 0; i <= MAX_LEVEL_IND; i++) ch->player.level[i] = classes >> i & 1 ? value : 0;
    }
    else if (!strcmp(what, "retreating")) {                          /* in percent */
        /* A monster that was taught nothing has no list of it. Whoever is in its shape has their own. */
        if (!value && !IS_PC(ch)) return;
        CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
        learns(ch, SKILL_RETREAT, value);
    }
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
    else if (!strcmp(what, "connected")) {
        lines[n].wait = 0;
        ch->desc = value ? &lines[n] : 0;
    }
    else if (!strcmp(what, "effect"))
        affect(ch, value == 0 ? SPELL_WEB : value == 1 ? SKILL_SPELL_SHIELD
               : value == 2 ? SPELL_CAMOUFLAGE : SKILL_CHAMELEON);
    else if (!strcmp(what, "carries")) carry(ch, value);             /* ITEM_* */
    else if (!strcmp(what, "ring")) wear(ch, value);                 /* AFF_* */
    else if (!strcmp(what, "special")) fate[n].special = value;
    else if (!strcmp(what, "trap")) fate[n].trap = value;
    else if (!strcmp(what, "saves")) fate[n].saves = value;
    else if (!strcmp(what, "rides")) {                               /* 101 percent: always */
        if (value && !ch->skills) CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
        if (ch->skills) learns(ch, SKILL_RIDE, value ? 101 : 0);
    }
    else if (!strcmp(what, "stumbles")) fate[n].stumbles = value;
    else {
        fprintf(stderr, "nobody can be %s\n", what);
        exit(2);
    }
}

static bool obey(char *kind)
{
    if (!strcmp(kind, "new")) start_again();
    else if (!strcmp(kind, "sky")) {
        weather_info.sunlight = number();
        weather_info.sky = number();
        time_info.month = number();
    }
    else if (!strcmp(kind, "room")) new_room();
    else if (!strcmp(kind, "exit")) new_exit();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "be")) be();
    else if (!strcmp(kind, "thing")) new_thing();
    else if (!strcmp(kind, "do")) work();
    else if (!strcmp(kind, "follow")) {
        struct char_data *ch = who[number()];
        add_follower(ch, who[number()], 1);
        nobody_reads_it();
    } else if (!strcmp(kind, "mount")) {
        struct char_data *ch = who[number()];
        MOUNTED(ch) = who[number()];
        RIDDEN(MOUNTED(ch)) = ch;
    } else if (!strcmp(kind, "fight")) {
        struct char_data *ch = who[number()], *other = who[number()];
        ch->specials.fighting = other;
        other->attackers++;
        ch->next_fighting = combat_list;
        combat_list = ch;
        GET_POS(ch) = POSITION_FIGHTING;
    } else if (!strcmp(kind, "hold")) {
        struct char_data *ch = who[number()];
        ch->specials.binding = ch->specials.fighting;
        ch->specials.binding->specials.binded_by = ch;
    } else if (!strcmp(kind, "swept")) {
        zone_table[number()].swapped = 1;
    } else if (!strcmp(kind, "then")) {
        effect[effects].after = number();
        effect[effects].gone = !strcmp(strtok(0, " \n"), "gone");
        effect[effects].who = number();
        effect[effects].room = effect[effects].gone ? 0 : number();
        effects++;
    } else if (!strcmp(kind, "move") || !strcmp(kind, "retreat") || !strcmp(kind, "run")) {
        bool walks = !strcmp(kind, "move"), runs = !strcmp(kind, "run");
        mover = who[number()];
        int command = runs ? 334 : number();
        char nothing[] = "", *argument = strtok(0, "\n");
        draw = walks || runs ? 0 : command;
        for (int i = 0; i < characters; i++) began[i] = who[i] ? who[i]->in_room : NOWHERE;
        events = 0;
        printf("{\"events\":[");
        if (walks) do_move(mover, "", command);
        else if (runs) do_run(mover, argument ? argument : nothing, command);
        else do_retreat(mover, argument ? argument : nothing, 367);
        printf("],");
        everything();
        effects = 0;
    } else if (!strcmp(kind, "mazes")) {
        gmcp_boot();
        printf("[");
        for (int i = 0; i < maze_count; i++)
            printf(i ? ",%ld" : "%ld", maze_rooms[i] - FIRST_ROOM);
        printf("]\n");
    } else if (!strcmp(kind, "unplaced")) unplaced();
    else if (!strcmp(kind, "sees")) sights();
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
    CREATE(mob_index, struct index_data, MOST + 2);
    mob_index++; /* for whoever is of no kind */
    CREATE(obj_index, struct index_data, MOST + 1);
    obj_index++; /* for what is of no kind, as in generate_indices */
    for (int i = -1; i < MOST; i++) obj_index[i].virt = i;
    top_of_mobt = MOST;
    top_of_objt = MOST - 1;
    CREATE(zone_table, struct zone_data, 4);
    top_of_zone_table = 3;
    assign_spell_pointers();
    stat_file = fopen("/dev/null", "w");
    for (int i = 0; i < 4; i++) zone_table[i].name = strdup("A zone");

    while (getline(&request, &size, stdin) > 0) {
        char *kind = strtok(request, " \n");
        if (!kind || !obey(kind)) {
            fprintf(stderr, "no such request: %s\n", kind ? kind : "");
            return 2;
        }
        if (rooms == MOST || characters == MOST || things == MOST || effects == MOST) return 3;
        fflush(stdout);
    }
    return 0;
}
