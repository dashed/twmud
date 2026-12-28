/* What an hour does to everybody in the C++ server: this program is linked with the server's own
 * objects (compile::driver), and has nothing in it that says how much. It reads a request from each
 * line: those of land.h, and
 *
 *   seed N                  the random numbers follow from N, as in drive/world.c
 *   lies ROOM ZONE SECTOR   the room is in this zone, and like this
 *   thing I KIND TIMER LIGHT
 *                           what the item is, in how many hours it goes bad, and for how long it
 *                           burns
 *   follow C LEADER         add_follower
 *   connect C               C reads from now on
 *   decays I HOW            its timer runs from now on: 0 a corpse, 1 that of a player, 2 scraps, 3
 *                           what a god gave back
 *   shield C IMMUNE RESISTS
 *                           what does nothing to C, and what only half (IMM_*)
 *   hour                    300 pulses: give_regens in the first of an hour, and the events of each
 *   storm PEACE SKY         beware_lightning under this sky (SKY_*); without PEACE no room is peaceful
 *   writes C                C is editing a text
 *   disaster N HOUR LIMIT   another_hour after the god orders disaster N. LIMIT bounds
 *                           the random draws of a closed land when nonzero
 *
 * The answer to an hour or a storm is some lines and an empty one: who idles or dies, then how
 * everybody and everything is, and where, before which other item there, or that it is gone, what each
 * player has read, how often random() was asked, and the next number of the other generator. All
 * others answer "done". */

#define main server_main
#include "main.c"
#undef main

#include <stdint.h>

#include "spell_util.h"
#include "multiclass.h"
#include "util_num.h"
#include "fight.h"
#include "proto.h"
#include "land.h"
#include "listeners.h"

#ifndef __THROW
#define __THROW
#endif

/* What it does is not for this program: only when it comes. */
static void noted_check_idling(struct char_data *ch)
{
    printf("idles %d\n", character(ch));
}

/* The end of these headers is outside their guards. */
#define ban_list_element ban_list_element_again
#define special_affect_type special_affect_type_again
#define specialaffects specialaffects_again
#define attack_hit_type attack_hit_type_again
#define check_idling noted_check_idling
#include "periodic.c"
#undef check_idling

/* The same for a death, after which they are there again with one hit point. */
static struct obj_data *noted_die(struct char_data *ch)
{
    printf("dies %d\n", character(ch));
    if (real_character(ch)->player.pkillinfo.status)
        printf("morgue %d\n", character(ch));
    GET_HIT(ch) = 1;
    update_pos(ch);
    return 0;
}

#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_of_weather
#define special_affect_type special_affect_type_of_weather
#define specialaffects specialaffects_of_weather
#define attack_hit_type attack_hit_type_of_weather
/* Where the hour hands control to the room, or to the next part of the game. */
static void noted_look(struct char_data *ch, char *, int)
{
    printf("look %d %ld\n", character(ch), (long)ch->in_room - first_room);
}

static void noted_death_trap(struct char_data *ch)
{
    printf("trap %d %ld\n", character(ch), (long)ch->in_room - first_room);
}

static void noted_hour(struct char_data *ch, int hour)
{
    printf("program %d %d\n", character(ch), hour);
}

static void noted_hour2(struct char_data *ch, int hour)
{
    printf("program2 %d %d\n", character(ch), hour);
}

#define do_look noted_look
#define do_death_trap noted_death_trap
#define mprog_weather_trigger noted_hour
#define mprog_weather_trigger2 noted_hour2
#define die noted_die
#include "weather.c"
#undef die
#undef mprog_weather_trigger2
#undef mprog_weather_trigger
#undef do_death_trap
#undef do_look

enum { NOW = 1749999990 };

/* ---- What the server asks the C library ---- */

static uint64_t seed;
static long drawn;
static long draw_limit;

/* SplitMix64, as conformance/src/world.rs has it too. */
long random(void) __THROW
{
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);

    if (draw_limit && drawn >= draw_limit) {
        fprintf(stderr, "disaster asked for more than %ld draws\n", draw_limit);
        exit(6);
    }
    drawn++;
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
    if (out) *out = NOW;
    return NOW;
}

static void begin_seed(void)
{
    seed = number();
    init_mm();
    drawn = 0;
}

/* ---- An hour ---- */

extern int pulse;
int corpse_timer(object_event *event, long now);
int pc_corpse_timer(object_event *event, long now);
int scraps_timer(object_event *event, long now);
int reimb_timer(object_event *event, long now);

static void forget(void)
{
    pulse = 0;
    last_char_hit = 0;
    event_init();
    listeners_forget();
}

static void lies(void)
{
    struct room_data *rp = real_roomp(first_room + number());

    rp->zone = number();
    rp->sector_type = number();
}

static void thing(void)
{
    struct obj_data *obj = what[number()];

    obj->obj_flags.type_flag = number();
    obj->obj_flags.timer = number();
    obj->obj_flags.value[2] = number();
}

static void follow(void)
{
    struct char_data *ch = who[number()];

    add_follower(ch, who[number()], 0);
}

/* As make_corpse, scrap and do_reimb ask for it, which all have it in a function of their own. */
static void decays(void)
{
    static const event_func how[] = {(event_func)corpse_timer, (event_func)pc_corpse_timer,
                                     (event_func)scraps_timer, (event_func)reimb_timer};
    struct obj_data *obj = what[number()];
    object_event *event;
    char name[] = "decays";

    CREATE(event, object_event, 1);
    event->object = obj;
    obj->corpse_timer = event_queue_pulse((event_t *)event, pulse, how[number()], name);
}

/* array_find looks for the first of which this is not so. */
static int is_another(int, void *one, void *other)
{
    return one != other;
}

static void print_item(int i)
{
    struct obj_data *obj = what[i];

    /* What is gone is not looked at. */
    if (array_find(&object_list, is_another, obj) < 0) {
        printf("item %d gone\n", i);
        return;
    }
    printf("item %d %d %d ", i, obj->obj_flags.timer, obj->obj_flags.value[2]);
    printf("before %d ", obj->equipped_by ? -1 : item(obj->next_content));
    if (obj->in_room != NOWHERE) printf("room %d\n", obj->in_room - first_room);
    else if (obj->carried_by) printf("carried %d\n", character(obj->carried_by));
    else if (obj->equipped_by) printf("worn %d %d\n", character(obj->equipped_by), obj->eq_pos);
    else if (obj->in_obj) printf("inside %d\n", item(obj->in_obj));
    else puts("nowhere");
}

static void shield(void)
{
    struct char_data *ch = who[number()];

    ch->M_immune = number();
    ch->immune = number();
}

static void hour(void)
{
    for (int i = 0; i < PULSE_PER_MUD_HOUR; i++) {
        pulse = (pulse + 1) % PULSE_PER_MUD_HOUR;
        if (!pulse) give_regens(pulse);
        event_process(pulse);
    }
}

extern char PeacefulFlag;

static void storm(void)
{
    PeacefulFlag = number();
    connected = connections;
    weather_info.sky = number();
    beware_lightning();
}

static void print_all(void)
{
    for (int i = 0; i < characters; i++) {
        struct char_data *ch = who[i];

        printf("character %d %d %d %d %d %d %d %d %ld %d %d\n", i, GET_HIT(ch), GET_MANA(ch),
               GET_MOVE(ch), GET_POS(ch), GET_COND(ch, DRUNK), GET_COND(ch, FULL),
               GET_COND(ch, THIRST), (long)AFF_FLAGS(ch), character(ch->master), GET_CON(ch));
    }
    for (int i = 0; i < items; i++) print_item(i);
    listeners_print();
    printf("drawn %ld\nnext %d\n\n", drawn, number_range(0, 1023));
}

static bool obey(char *kind)
{
    if (!strcmp(kind, "disaster")) {
        DISASTER = number();
        DISASTERNUM = 0;
        time_info.hours = number() - 1;
        time_info.day = 0;
        draw_limit = number();
        another_hour(1);
        draw_limit = 0;
        for (int i = 0; i < characters; i++) {
            long room = who[i]->in_room;
            printf("room %d %ld\n", i, room == NOWHERE ? -1L : room - first_room);
        }
        print_all();
        return true;
    }
    if (!strcmp(kind, "hour")) {
        hour();
        print_all();
        return true;
    }
    if (!strcmp(kind, "storm")) {
        storm();
        print_all();
        return true;
    }
    if (!strcmp(kind, "seed")) begin_seed();
    else if (!strcmp(kind, "lies")) lies();
    else if (!strcmp(kind, "thing")) thing();
    else if (!strcmp(kind, "decays")) decays();
    else if (!strcmp(kind, "shield")) shield();
    else if (!strcmp(kind, "follow")) follow();
    else if (!strcmp(kind, "connect")) listeners_connect();
    else if (!strcmp(kind, "writes")) {
        static char *page;
        who[number()]->desc->str = &page;
    }
    else return false;
    puts("done");
    return true;
}

int main(void)
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    assign_max_race_attributes();
    land_forget = forget;
    return land_serve(obey);
}
