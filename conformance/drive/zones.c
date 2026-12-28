/* What a reset of a zone does in the C++ server: this program is linked with the server's own
 * objects (compile::driver), and has nothing in it that carries out a command of a zone or decides
 * when a zone is due. It reads a request from each line, and answers with some lines and an empty
 * one.
 *
 *   seed N                  the random numbers follow from N, as in drive/world.c
 *   script N...             the next answers of random(). Whoever asks for more ends the program
 *   then N                  and after them they follow from N
 *   property KIND LEVEL LENGTH EFFECTS
 *                           an item of this kind and level gets a random property (add_random_obj).
 *                           Its name has so many letters, and so many effects are taken
 *
 *   catalogue               the internal number and name in each position of random_nodes
 *   chosen N KIND LEVEL LENGTH EFFECTS
 *                           the item gets the property in position N without the lottery
 *
 *   limits KIND LEVEL       a line for each limit from -3 to 5: whether an item of this kind and level
 *                           stays (UnderLimit), 100 times for each count of its kind from 0 to 6,
 *                           first as the server starts and then later
 *
 * and in a folder with the files of a world
 *
 *   load                    the world, with nobody and nothing in it, as boot_db (db.c) makes it. Then
 *                           the random numbers begin again
 *   time T                  the Unix time is this from the next pulse on
 *   start                   the resets with which boot_db goes on
 *   reset ZONE              reset_zone at any later time
 *   beat N                  N more pulses: the events of each, and zone_update in the first of an hour
 *   hour                    zone_update alone, and no timer has its turn
 *   fire ZONE               its timer goes off now, whenever it is due
 *   player N ROOM GOD       this player plays in this room (char_to_room), and is a god or not
 *   listener N ROOM SHAPE SILENCED POSITION
 *                           somebody new is there: SHAPE is 0 for a player, 1 for a monster, and 2 for
 *                           a player in the shape of one. SILENCED is AFF_SILENCE
 *   create ROOM             a builder makes a room with an unused number
 *   swapzone WHICH          ask for a sweep, with no connection to read the answer
 *   zreset N WHICH          this player types it, and is a god
 *   show TRUST WHAT         all that a god reads in one piece, in hexadecimal
 *   idle N                  the player loses the connection, and stays in the room
 *   gone ROOM N             whoever is the Nth in this room, from 0, goes for good with all they
 *                           have, if it is a monster
 *   used ROOM N             so does the Nth item that lies there
 *   door ROOM EXIT FLAGS    the door is like this now
 *   zones                   how old each zone is
 *   state                   everybody and everything that is in a room, the doors, and the timers
 *
 * What the server's functions do meanwhile is noted, one line for each thing. */

#define main server_main
#include "main.c"
#undef main

#include <stdarg.h>
#include <stdint.h>

/* What db.world.c includes, before the names below mean something else. */
#include "hash.h"
#include "handler.h"
#include "find.h"
#include "utility.h"
#include "opinion.h"
#include "spell_util.h"
#include "act.h"
#include "proto.h"
#include "statistic.h"
#include "db.random.h"
#include "mobprog2.h"
#include "varfunc.h"

#ifndef __THROW
#define __THROW
#endif

/* When an hour of the game begins, in 1990. */
static time_t the_time = 650336715, next_time = 650336715;

static void note(const char *format, ...);
static struct char_data *noted_make_mobile(int kind, int type);
static void noted_char_to_room(const char *by, struct char_data *ch, room_num room);
static void noted_add_follower(struct char_data *ch, struct char_data *leader, int shadow);
static void noted_equip_char(struct char_data *ch, struct obj_data *obj, int slot);
static void noted_extract_obj(const char *by, struct obj_data *obj);
static void noted_purge_char(struct char_data *ch);
static void noted_send_to_room(const char *text, int room);

/* The end of db.h is outside its guard. */
#define ban_list_element ban_list_element_for_zones
#define special_affect_type special_affect_type_for_zones
#define specialaffects specialaffects_for_zones
#define attack_hit_type attack_hit_type_for_zones

/* Only reset_zone asks for the time here, and it has these two. */
#define time(out) (printf("reset %d %d\n", zone, init), the_time)
#define log_msg(text) note("log %s", text)
#define make_mobile noted_make_mobile
#define char_to_room(ch, room) noted_char_to_room(__func__, ch, room)
#define add_follower noted_add_follower
#define equip_char noted_equip_char
#define extract_obj(obj) noted_extract_obj(__func__, obj)
#define purge_char noted_purge_char
#define send_to_room noted_send_to_room
#include "db.world.c"
#undef time
#undef log_msg
#undef make_mobile
#undef char_to_room
#undef add_follower
#undef equip_char
#undef extract_obj
#undef purge_char
#undef send_to_room

static void noted_send_to_char(const char *text, struct char_data *ch);
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_sounds
#define special_affect_type special_affect_type_for_sounds
#define specialaffects specialaffects_for_sounds
#define attack_hit_type attack_hit_type_for_sounds
#define send_to_char noted_send_to_char
#include "Sound.c"
#undef send_to_char

/* boot_db itself, up to the last zone. What has nothing to do with them is left out: texts, players,
 * help, fights, socials. Which zone is reset, and which one is swept, it says
 * itself, and "start" does the first. */
void nothing(void) {}
int no_text(const char *, char *, int) { return 1; }
void noted_first_reset(int zone, int init);
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_boot
#define special_affect_type special_affect_type_for_boot
#define specialaffects specialaffects_for_boot
#define attack_hit_type attack_hit_type_for_boot
#define file_to_string no_text
#define boot_players(...) ((void)0)
#define build_help_index nothing
#define load_messages nothing
#define boot_social_messages nothing
#define boot_pose_messages nothing
#define boot_zoneh nothing
#define load_banned nothing
#define setup_random_tree nothing
#define fprintf(...) ((void)0)
#define loadcorpse() return
#define reset_zone noted_first_reset
#include "db.c"
#undef file_to_string
#undef boot_players
#undef setup_random_tree
#undef fprintf
#undef loadcorpse
#undef reset_zone

typedef struct { event_t event; struct char_data *mob; } mob_event_t; /* db.mobile.c */
int mob_sound_proc(mob_event_t *event, long now);
int obj_sound_timer(object_event *event, int now);

extern list_head pulse_events[PULSE_PER_MUD_HOUR];

/* ---- What the server asks the C library, and a request decides here ---- */

static uint64_t seed;
static long drawn; /* how often random() was asked */
static long script[64];
static int scripted, script_at;
static int no_more; /* the script is all there is */

/* SplitMix64, as conformance/src/world.rs has it too, or what the script says. */
long random(void) __THROW
{
    uint64_t z;

    drawn++;
    if (script_at < scripted) return script[script_at++];
    if (no_more) {
        printf("random() is asked again, and only %d numbers were prepared\n", scripted);
        exit(3);
    }
    z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return (long)((z ^ (z >> 31)) >> 33);
}

/* init_mm (xrand.c) starts the other generator from the clock. */
int gettimeofday(struct timeval *now, void *) __THROW
{
    now->tv_sec = (time_t)(seed & 0x3fffffff);
    now->tv_usec = 0;
    return 0;
}

time_t time(time_t *out) __THROW
{
    if (out) *out = the_time;
    return the_time;
}

static long argument(void)
{
    char *word = strtok(0, " \n");

    if (!word) {
        fprintf(stderr, "a number is missing\n");
        exit(2);
    }
    return atol(word);
}

/* ---- What is noted ---- */

static bool noting;

/* A line, with how many random numbers were drawn before it. */
static void note(const char *format, ...)
{
    va_list rest;

    if (!noting) return;
    va_start(rest, format);
    vprintf(format, rest);
    va_end(rest);
    printf(" @%ld\n", drawn);
}

static struct char_data *noted_make_mobile(int kind, int type)
{
    struct char_data *mob = make_mobile(kind, type);

    note("made %d", mob_index[kind].virt);
    return mob;
}

/* A sweep does it, and not a reset. */
static bool sweeps(const char *function)
{
    return !strcmp(function, "clean_one_room");
}

static void noted_char_to_room(const char *by, struct char_data *ch, room_num room)
{
    if (sweeps(by)) note("banishes");
    else note("arrived %ld", room);
    char_to_room(ch, room);
}

static void noted_add_follower(struct char_data *ch, struct char_data *leader, int shadow)
{
    add_follower(ch, leader, shadow);
    note("follows %d", mob_index[leader->nr].virt);
}

static void noted_equip_char(struct char_data *ch, struct obj_data *obj, int slot)
{
    int kind = obj_index[obj->item_number].virt;

    equip_char(ch, obj, slot);
    if (obj->in_room == NOWHERE) note("worn %d %d", kind, slot);
    else note("zapped %d", kind);
}

enum { PLAYERS = 256 };
static struct descriptor_data *players[PLAYERS];

static int player_number(struct char_data *ch)
{
    for (int which = 0; which < PLAYERS; ++which)
        if (players[which] && players[which]->character == ch)
            return which;
    abort();
}

/* What a player hears. */
static void noted_send_to_char(const char *text, struct char_data *ch)
{
    int which;

    if (!*text) return;
    which = player_number(ch);
    printf("hears %d ", which);
    for (; *text; text++)
        if (*text >= ' ') putchar(*text);
        else putchar('/');
    putchar('\n');
}

static void noted_extract_obj(const char *by, struct obj_data *obj)
{
    if (sweeps(by)) note("removes %d", obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt);
    extract_obj(obj);
}

static void noted_purge_char(struct char_data *ch)
{
    note("ends %d", mob_index[ch->nr].virt);
    purge_char(ch);
}

static void noted_send_to_room(const char *text, int room)
{
    note("cleans %d", room);
    send_to_room(text, room);
}

/* ---- Printing ---- */

static void print_item(struct obj_data *obj)
{
    int i;

    printf("item %d|%s|%s|%lu|", obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt,
           ss_data(obj->short_description), ss_data(obj->name),
           (unsigned long)GET_OBJ_EXTRA(obj));
    for (i = 0; i < 4; i++)
        printf("%d ", obj->obj_flags.value[i]);
    printf("|%ld|%d|", (long)obj->obj_flags.level, obj->obj_flags.tick);
    for (i = 0; i < MAX_OBJ_AFFECT; i++)
        printf("%d:%ld ", obj->affected[i].location, obj->affected[i].modifier);
    putchar('\n');
}

/* An item and all that is in it. */
static void print_all(const char *where, struct obj_data *obj)
{
    for (; obj; obj = obj->next_content) {
        printf("%s ", where);
        print_item(obj);
        print_all("in it", obj->contains);
        if (obj->contains) printf("out\n");
    }
}

static void print_dislikes(int which, Opinion *o)
{
    if (which & HATE_SEX) printf("sex %d ", o->sex);
    if (which & HATE_RACE) printf("race %d ", o->race);
    if (which & HATE_CLASS) printf("class %d ", o->clss);
    if (which & HATE_EVIL) printf("evil %d ", o->evil);
    if (which & HATE_GOOD) printf("good %d ", o->good);
    if (which & HATE_VNUM) printf("kind %d ", o->vnum);
    putchar('|');
}

static void print_room(int number, struct room_data *room, void *)
{
    struct char_data *ch;
    int i;

    printf("room %d", number);
    for (i = 0; i < NUM_OF_DIRS; i++)
        if (room->dir_option[i]) printf(" %d:%d", i, room->dir_option[i]->exit_info);
    putchar('\n');
    for (ch = room->people; ch; ch = ch->next_in_room) {
        if (IS_PC(ch)) {
            printf("player %d\n", player_number(ch));
            continue;
        }
        /* What they wear changes most other numbers, and that is not compared here. */
        printf("monster %d|%d|%ld|%d|%lu|%d|", mob_index[ch->nr].virt, GET_GOLD(ch), (long)GET_EXP(ch), ch->specials.tick, ch->specials.mob_act,
               IS_AFFECTED(ch, AFF_CHARM) != 0);
        printf("%d|", ch->master ? mob_index[ch->master->nr].virt : -1);
        print_dislikes(ch->hatefield, &ch->hates);
        print_dislikes(ch->fearfield, &ch->fears);
        putchar('\n');
        for (i = 0; i < MAX_WEAR; i++)
            if (ch->equipment[i]) {
                printf("%d ", i);
                print_all("worn", ch->equipment[i]);
            }
        print_all("carried", ch->carrying);
    }
    print_all("here", room->contents);
}

/* What each timer is for, those that go off next first. */
static void print_timers(void)
{
    event_t *event;
    int i;

    for (i = 1; i <= PULSE_PER_MUD_HOUR; i++) {
        int slot = (pulse + i) % PULSE_PER_MUD_HOUR;

        START_ITER(iter, event, event_t*, &pulse_events[slot]) {
            printf("timer %d ", slot);
            if (event->proc == (event_func)mob_sound_proc)
                printf("monster %d\n", mob_index[((mob_event_t*)event)->mob->nr].virt);
            else if (event->proc == (event_func)obj_sound_timer)
                printf("item %d\n", obj_index[((object_event*)event)->object->item_number].virt);
            else if (event->proc == (event_func)zone_update_proc) printf("zone %s\n", event->tag);
            else printf("of another part: %s\n", event->tag); /* a river, a teleport */
        } END_ITER(iter);
    }
}

/* ---- The requests ---- */

static uint64_t seeded_with;

static void seeded(uint64_t with)
{
    seed = seeded_with = with;
    init_mm();
    drawn = scripted = script_at = no_more = 0;
}

static void begin_seed(void) { seeded(argument()); }

static void begin_script(void)
{
    char *word;

    drawn = scripted = script_at = 0;
    no_more = 1;
    while ((word = strtok(0, " \n")))
        script[scripted++] = atol(word);
}

static void goes_on(void)
{
    seed = argument();
    no_more = 0;
}

static void catalogue(void)
{
    for (int i = 0; random_nodes[i].num; i++)
        printf("%ld %s\n", random_nodes[i].num, random_nodes[i].name);
}

static void property(int choice = -1)
{
    struct obj_data *obj = create_object();
    char name[128];
    int i, length, taken;

    obj->item_number = -1;
    obj->obj_flags.type_flag = argument();
    obj->obj_flags.level = argument();
    length = argument();
    taken = argument();
    memset(name, 'x', sizeof name);
    name[length] = 0;
    obj->short_description = ss_make(name);
    obj->name = ss_make("thing");
    for (i = 0; i < taken; i++) {
        obj->affected[i].location = APPLY_CHAR_WEIGHT;
        obj->affected[i].modifier = i;
    }
    if (choice < 0)
        add_random_obj(obj);
    else {
        int n = 0;

        while (random_nodes[n].num)
            n++;
        if (choice >= n)
            abort();
        add_random_obj(choice, obj);
    }
    print_item(obj);
    printf("drawn %ld\n", drawn);
    free_obj(obj);
}

static void limits(void)
{
    struct index_data kinds[1] = {{0}}, *all = obj_index;
    int kind = argument();
    long level = argument();
    int top = top_of_objt, limit, init, count, i;

    obj_index = kinds;
    top_of_objt = 0;
    for (limit = -3; limit <= 5; limit++) {
        for (init = 1; init >= 0; init--)
            for (count = 0; count <= 6; count++) {
                kinds[0].number = count;
                for (i = 0; i < 100; i++)
                    putchar(UnderLimit(0, limit, init, level, kind) ? '1' : '0');
            }
        putchar('\n');
    }
    obj_index = all;
    top_of_objt = top;
}

static struct { int zone, init; } first[300];
static int firsts;

void noted_first_reset(int zone, int init)
{
    if (firsts == sizeof first / sizeof *first) abort();
    first[firsts].zone = zone;
    first[firsts++].init = init;
}

static void load(void)
{
    boot_db();
    pulse = 0;
    booting = 0; /* boot_db says so after the corpses, and here it ends before them */
    /* It has drawn the weather. */
    seeded(seeded_with);
}

static void start(void)
{
    booting = 1;
    for (int i = 0; i < firsts; i++)
        reset_zone(first[i].zone, first[i].init);
    booting = 0;
    firsts = 0;
}

static void beat(void)
{
    long more = argument();

    for (; more > 0; more--) {
        the_time = next_time;
        pulse = (pulse + 1) % PULSE_PER_MUD_HOUR;
        event_process(pulse);
        if (!pulse) zone_update();
    }
}

static void fire(void)
{
    int zone = argument(), i;
    event_t *event, *its = 0;

    for (i = 1; i <= PULSE_PER_MUD_HOUR && !its; i++) {
        START_ITER(iter, event, event_t*, &pulse_events[(pulse + i) % PULSE_PER_MUD_HOUR]) {
            if (!its && event->proc == (event_func)zone_update_proc && atoi(event->tag) == zone)
                its = event;
        } END_ITER(iter);
    }
    if (!its) return;
    event_cancel(its, 0);
    its->proc(its, pulse);
}

static struct descriptor_data *new_player(int which)
{
    struct descriptor_data *d;

    CREATE(d, struct descriptor_data, 1);
    CREATE(d->character, struct char_data, 1);
    clear_char(d->character);
    d->character->player.name = ss_make("Somebody");
    d->character->nr = -1;
    array_insert(&character_list, d->character);
    return players[which] = d;
}

static void listener(void)
{
    int which = argument();
    long room = argument();
    int shape = argument();
    struct char_data *ch;

    if (!shape) ch = new_player(which)->character;
    else {
        CREATE(players[which], struct descriptor_data, 1);
        ch = players[which]->character = make_mobile(0, REAL);
        if (shape == 2) SET_BIT(ch->specials.mob_act, ACT_POLYSELF);
    }
    if (argument()) SET_BIT(AFF_FLAGS(ch), AFF_SILENCE);
    GET_POS(ch) = argument();
    char_to_room(ch, room);
}

static void player(void)
{
    int which = argument();
    long room = argument();
    struct descriptor_data *d = players[which];

    if (!d) d = new_player(which);
    else {
        if (d->character->desc) list_delete(&descriptor_list, &d->link);
        char_from_room(d->character);
    }
    d->character->player.trust = argument();
    /* Nobody reads what is written to a socket that is none. */
    d->character->desc = d;
    list_push(&descriptor_list, &d->link);
    char_to_room(d->character, room);
}

static void zreset(void)
{
    struct char_data *ch = players[argument()]->character;

    ch->player.trust = TRUST_CREATOR;
    char blank[] = "";
    char *text = strtok(0, "\n");
    do_zreset(ch, text ? text : blank, 0);
}

/* No player joins the zone or wakes it by reading a list. */
static void show(void)
{
    struct descriptor_data d = {};
    struct char_data ch = {};
    char *text, *rest;
    int size;

    d.character = &ch;
    ch.desc = &d;
    ch.player.trust = argument();
    SET_BIT(ch.specials.flags, PLR_CONTINUOUS);
    rest = strtok(0, "\n");
    do_show(&ch, rest ? rest : (char *)"", 0);

    size = d.output.waiting + 1;
    CREATE(text, char, size);
    while (get_from_q(&d.output, text, size)) {
        for (const unsigned char *p = (const unsigned char *)text; *p; p++)
            printf("%02x", *p);
        putchar('\n');
    }
    FREE(text);
}

static void idle(void)
{
    struct descriptor_data *d = players[argument()];

    list_delete(&descriptor_list, &d->link);
    d->character->desc = 0;
}

static void gone(void)
{
    struct char_data *ch = real_roomp(argument())->people;
    long before = argument();
    int i;

    while (ch && before--)
        ch = ch->next_in_room;
    if (!ch || IS_PC(ch)) return;
    for (i = 0; i < MAX_WEAR; i++)
        if (ch->equipment[i]) extract_obj(ch->equipment[i]);
    while (ch->carrying)
        extract_obj(ch->carrying);
    extract_char(ch);
}

static void used(void)
{
    struct obj_data *obj = real_roomp(argument())->contents;
    long before = argument();

    while (obj && before--)
        obj = obj->next_content;
    if (obj) extract_obj(obj);
}

static void door(void)
{
    struct room_data *room = real_roomp(argument());
    int exit = argument();

    room->dir_option[exit]->exit_info = argument();
}

static void print_zones(void)
{
    int i;

    for (i = 0; i <= top_of_zone_table; i++)
        printf("zone %d %d %d %ld\n", i, zone_table[i].age, zone_table[i].swapped,
               zone_table[i].reset_cycle);
}

static bool obey(char *request)
{
    if (!strcmp(request, "seed")) begin_seed();
    else if (!strcmp(request, "script")) begin_script();
    else if (!strcmp(request, "then")) goes_on();
    else if (!strcmp(request, "property")) property();
    else if (!strcmp(request, "catalogue")) catalogue();
    else if (!strcmp(request, "chosen")) property(argument());
    else if (!strcmp(request, "limits")) limits();
    else if (!strcmp(request, "load")) load();
    else if (!strcmp(request, "time")) next_time = argument();
    else if (!strcmp(request, "start")) start();
    else if (!strcmp(request, "reset")) reset_zone(argument(), 0);
    else if (!strcmp(request, "beat")) beat();
    else if (!strcmp(request, "hour")) zone_update();
    else if (!strcmp(request, "fire")) fire();
    else if (!strcmp(request, "create")) {
        room_num number = argument();
        if (real_roomp(number)) abort();
        CreateOneRoom(number);
    }
    else if (!strcmp(request, "player")) player();
    else if (!strcmp(request, "listener")) listener();
    else if (!strcmp(request, "idle")) idle();
    else if (!strcmp(request, "swapzone")) do_swapzone(NULL, strtok(0, " "), 0);
    else if (!strcmp(request, "zreset")) zreset();
    else if (!strcmp(request, "show")) show();
    else if (!strcmp(request, "gone")) gone();
    else if (!strcmp(request, "used")) used();
    else if (!strcmp(request, "door")) door();
    else if (!strcmp(request, "zones")) print_zones();
    else if (!strcmp(request, "state")) {
        room_iterate((room_iterate_func)print_room, 0);
        print_timers();
        /* Nothing else shows at once that a generator was asked too often. */
        const long before = drawn;
        printf("next %d drawn %ld randoms %ld\n", number_range(0, 1023), before, random_count);
    }
    else return false;
    return true;
}

int main(void)
{
    char *line = 0;
    size_t size = 0;

    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    event_init();
    setup_random_tree();
    while (getline(&line, &size, stdin) > 0) {
        char *request = strtok(line, " \n");

        noting = request && strcmp(request, "load");
        if (!request || !obey(request)) {
            fprintf(stderr, "no such request: %s\n", request ? request : "");
            return 2;
        }
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
