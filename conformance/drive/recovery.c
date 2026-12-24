/* What an hour does to everybody in the C++ server: this program is linked with the server's own
 * objects (compile::driver), and has nothing in it that says how much. It reads a request from each
 * line: those of land.h, and
 *
 *   seed N                  the random numbers follow from N, as in drive/world.c
 *   body SHAPE FLAGS AFFECTED POSITION CLASSES LEVEL RACE AGE CONSTITUTION MEDITATION FULL THIRST
 *        SECTOR ROOM HIT MANA MOVEMENT (LEVEL of each class)...
 *                           somebody with these numbers, in a room with these flags. SHAPE is 1 for
 *                           a monster (ACT_ISNPC), and AGE is in years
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
 *
 * The answer to a body is a line: its constitution as it counts in play, the most that it can have of
 * mana, hit points and movement (limits.c), what it gets back of hit points, mana and movement
 * (periodic.c), whether it reads something about it, and how many random numbers were drawn.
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

#ifndef __THROW
#define __THROW
#endif

static bool told;

static void noted_send_to_char(const char *text, struct char_data *ch)
{
    told = true;
    send_to_char(text, ch);
}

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
#define send_to_char noted_send_to_char
#define check_idling noted_check_idling
#include "periodic.c"
#undef check_idling
#undef send_to_char

/* The same for a death, after which they are there again with one hit point. */
static void noted_die(struct char_data *ch)
{
    printf("dies %d\n", character(ch));
    GET_HIT(ch) = 1;
    update_pos(ch);
}

#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_of_weather
#define special_affect_type special_affect_type_of_weather
#define specialaffects specialaffects_of_weather
#define attack_hit_type attack_hit_type_of_weather
#define die noted_die
#include "weather.c"
#undef die

enum { HERE = 1800, NOW = 1750000000 };

/* ---- What the server asks the C library ---- */

static uint64_t seed;
static long drawn;

/* SplitMix64, as conformance/src/world.rs has it too. */
long random(void) __THROW
{
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);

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

/* ---- One body ---- */

static struct char_data *one;
static struct room_data room;

static void begin_seed(void)
{
    seed = number();
    init_mm();
    drawn = 0;
}

static void body(void)
{
    int i, hit, mana, movement;
    long years;

    one->specials.mob_act = number() ? ACT_ISNPC : 0;
    one->specials.mob_act |= number();
    AFF_FLAGS(one) = number();
    GET_POS(one) = number();
    one->player.clss = number();
    one->player.maxlevel = number();
    GET_RACE(one) = number();
    /* In the middle of a year. Before a birth the years are below 0. */
    years = number();
    one->player.time.birth = NOW - years * SECS_PER_MUD_YEAR
                             - (years < 0 ? -1 : 1) * SECS_PER_MUD_YEAR / 2;
    one->abilities.con = number();
    one->skills[SKILL_MEDITATE].learned = number();
    GET_COND(one, FULL) = number();
    GET_COND(one, THIRST) = number();
    room.sector_type = number();
    room.room_flags = number();
    one->points.max_hit = number();
    one->points.max_mana = number();
    one->points.max_move = number();
    for (i = 0; i <= MAX_LEVEL_IND; i++)
        GET_LEVEL(one, i) = number();
    told = false;
    hit = hit_gain(one);
    mana = mana_gain(one);
    movement = move_gain(one);
    printf("%d %d %d %d %d %d %d %d %ld\n", GET_CON(one), mana_limit(one), hit_limit(one),
           move_limit(one), hit, mana, movement, told, drawn);
}

/* ---- An hour ---- */

extern int pulse;
int corpse_timer(object_event *event, long now);
int pc_corpse_timer(object_event *event, long now);
int scraps_timer(object_event *event, long now);
int reimb_timer(object_event *event, long now);

static int connections;
static struct descriptor_data *connection[MOST];

static void forget(void)
{
    pulse = 0;
    last_char_hit = 0;
    event_init();
    list_init(&descriptor_list, 0);
    connections = 0;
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

static void connect(void)
{
    struct descriptor_data *d;

    CREATE(d, struct descriptor_data, 1);
    d->character = who[number()];
    d->connected = CON_PLYNG;
    d->character->desc = d;
    list_push(&descriptor_list, &d->link);
    connection[connections++] = d;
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
    for (int c = 0; c < connections; c++) {
        struct txt_q *queue = &connection[c]->output;

        for (struct txt_block *block = queue->head; block; block = block->next) {
            /* check_peaceful sends lightning's victims a text without a letter. */
            if (!*block->text) continue;
            printf("read %d ", character(connection[c]->character));
            put_text(block->text);
            putchar('\n');
        }
        queue->head = queue->tail = 0;
    }
    printf("drawn %ld\nnext %d\n\n", drawn, number_range(0, 1023));
}

static bool obey(char *kind)
{
    if (!strcmp(kind, "body")) {
        body();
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
    else if (!strcmp(kind, "connect")) connect();
    else return false;
    puts("done");
    return true;
}

int main(void)
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    CREATE(one, struct char_data, 1);
    clear_char(one);
    CREATE(one->skills, struct char_skill_data, MAX_SKILLS);
    room.number = HERE;
    room_db[HERE] = &room;
    top_of_world = HERE;
    assign_max_race_attributes();
    one->in_room = HERE;
    land_forget = forget;
    return land_serve(obey);
}
