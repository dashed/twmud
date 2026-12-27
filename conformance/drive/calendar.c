/* The game's clock without the rest of the game loop: this program is linked with the
 * server's own objects (compile::driver) and has nothing in it that decides a date.
 *
 * It includes the server's weather.c in the place of weather.o, so that it can note what that
 * file asks of the rest of the game: each random number with its bounds, each text, each program
 * of a monster, in the order in which it asks, and what the game's clock shows at that moment.
 *
 * It reads a command from each line:
 *
 *   start TIME SEED     a server starts at this Unix time (reset_time in db.c)
 *   old-way            an hour at a pier that already has an east exit
 *   hour NUMBER...      a game hour passes as in the game loop (weather_and_time in weather.c),
 *                       and random() first gives these numbers
 *   serve TIME          the same as start, but the numbers are those of the C library and of xrand.c,
 *                       both seeded with this time, as main in main.c does it. Only with the GNU C
 *                       library, whose rand is its random
 *   number FROM TO      the rest of the game draws a number (number)
 *   range FROM TO       and one from the other generator (number_range)
 *   disaster N          a god orders one, or pirates
 *   pirates N
 *   sky N               a spell changes the sky
 *   weather better      or worse: a player casts the spell for it (cast_control_weather in spells.c)
 *   pier N              0 for no rooms, 1 for the rooms and pirates, 2 for the rooms alone
 *   age BIRTH TIME      how old who was born then is at this time (age in utility.c)
 *   played SECONDS      real_time_passed in utility.c
 *
 * For `start` and `hour` it answers with a line for each thing that weather.c asked for, and then
 * one that begins with =. There is a tab between the parts of a line, and \n and \r in a text are
 * written like that. Other commands have a line that begins with = as their only answer. */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "array.h"

/* All that weather.c includes, before its calls get other names. (main.c has db.h.) */
#include "structs.h"
#include "utils.h"
#include "comm.h"
#include "handler.h"
#include "weather.h"
#include "utility.h"
#include "multiclass.h"
#include "fight.h"
#include "interpreter.h"
#include "proto.h"
#include "trap.h"
#include "mobprog2.h"
#include "spells.h"

#ifndef __THROW
#define __THROW
#endif

/* The game calls these instead of the C library's. */
static time_t now;

time_t time(time_t *out) __THROW
{
    if (out)
        *out = now;
    return now;
}

/* The numbers that a command gave, and then those of a generator that anybody can repeat. */
static struct {
    long given[64];
    int first, last;
    unsigned long long state;
    long drawn;
    int library; /* those of the C library instead */
} chance;

long random(void) __THROW
{
    chance.drawn++;
    if (chance.first < chance.last)
        return chance.given[chance.first++];
    if (chance.library)
        return rand();
    chance.state = chance.state * 6364136223846793005ULL + 1442695040888963407ULL;
    return (long)(chance.state >> 33);
}

void reset_time(void);
void cast_control_weather(ubyte level, struct char_data *ch, char *arg, int type,
                          struct char_data *victim, struct obj_data *obj);

/* The world: a room outdoors with a player and a monster, an item, and the pirates' rooms. */
enum { OUTSIDE_ROOM = 1, PIER = 3144 };
static struct room_data outside;
static struct index_data item;
static struct char_data player, monster, pirate;
static int rooms_alone;
static struct descriptor_data connection;

/* The way from the pier to the ship of the pirates. */
static struct room_direction_data *way(void)
{
    struct room_data *pier = real_roomp(PIER);

    return pier ? pier->dir_option[1] : 0;
}

static void print_text(const char *c)
{
    for (; *c; c++)
        if (*c == '\n')
            fputs("\\n", stdout);
        else if (*c == '\r')
            fputs("\\r", stdout);
        else
            putchar(*c);
}

static void print_date(const struct time_info_data *date)
{
    printf("%d %d %d %d", date->hours, date->day, date->month, date->year);
}

/* The beginning of a line about what weather.c asked for just now. */
static void note(const char *what)
{
    print_date(&time_info);
    printf("\t%s\t", what);
}

static void note_text(const char *what, const char *text)
{
    note(what);
    print_text(text);
    putchar('\n');
}

static int noted_number(int from, int to)
{
    note("number");
    printf("%d %d\n", from, to);
    return number(from, to);
}

static int noted_dice(int count, int size)
{
    note("dice");
    printf("%d %d\n", count, size);
    return dice(count, size);
}

#define TEXT(name) \
    static void noted_##name(const char *text) { note_text(#name, text); name(text); }
TEXT(send_to_all)
TEXT(send_to_outdoor)
TEXT(send_to_indoor)
TEXT(send_to_all_formatted)
TEXT(send_to_outdoor_formatted)
TEXT(send_to_indoor_formatted)
TEXT(slog)

/* What follows is the rest of the game, which is not here. All that the clock can notice of it
 * is that it draws random numbers too, so each of these draws one. */
static void noted_GrowPlants(int)
{
    note_text("GrowPlants", "");
    random();
}

/* A marker for the old door. Observe its handoff to free_exit without allocating it. */
static struct room_direction_data old_way;

static void noted_free_exit(struct room_direction_data *door)
{
    if (door == &old_way)
        note_text("free_exit", "old door");
    else
        free_exit(door);
}

static struct char_data *noted_make_mobile(int number, int)
{
    note("make_mobile");
    printf("%d %ld\n", number, way() ? (long)way()->to_room : -1);
    random();
    return rooms_alone ? 0 : &pirate;
}

static void noted_char_to_room(struct char_data *, int room)
{
    note("char_to_room");
    printf("%d\n", room);
}

static void note_program(const char *which, struct char_data *ch, int hour)
{
    note(which);
    printf("%s %d\n", ch == &player ? "player" : "monster", hour);
    random();
}

void noted_weather_trigger(struct char_data *ch, int hour)
{
    note_program("mprog_weather_trigger", ch, hour);
}

void noted_weather_trigger2(struct char_data *ch, int hour)
{
    note_program("mprog_weather_trigger2", ch, hour);
}

#define number(from, to) noted_number(from, to)
#define dice(count, size) noted_dice(count, size)
#define send_to_all(text) noted_send_to_all(text)
#define send_to_outdoor(text) noted_send_to_outdoor(text)
#define send_to_indoor(text) noted_send_to_indoor(text)
#define send_to_all_formatted(text) noted_send_to_all_formatted(text)
#define send_to_outdoor_formatted(text) noted_send_to_outdoor_formatted(text)
#define send_to_indoor_formatted(text) noted_send_to_indoor_formatted(text)
#define slog(text) noted_slog(text)
#define GrowPlants(nothing) noted_GrowPlants(nothing)
#define make_mobile(number, type) noted_make_mobile(number, type)
#define char_to_room(ch, room) noted_char_to_room(ch, room)
/* proto.h has no include guard and declares these two again. */
#define mprog_weather_trigger noted_weather_trigger
#define mprog_weather_trigger2 noted_weather_trigger2
/* And db.h has these outside of its own. */
#define ban_list_element ban_list_element_again
#define special_affect_type special_affect_type_again
#define specialaffects specialaffects_again
#define free_exit(door) noted_free_exit(door)
#include "weather.c"
#undef free_exit
#undef number
#undef dice
#undef send_to_all
#undef send_to_outdoor
#undef send_to_indoor
#undef send_to_all_formatted
#undef send_to_outdoor_formatted
#undef send_to_indoor_formatted
#undef slog
#undef GrowPlants
#undef make_mobile
#undef char_to_room
#undef mprog_weather_trigger
#undef mprog_weather_trigger2
#undef ban_list_element
#undef special_affect_type
#undef specialaffects

/* Print what the player was told since the last call, or throw it away. */
static void told(int print)
{
    struct txt_block *block, *next;

    for (block = connection.output.head; block; block = next) {
        if (print)
            print_text(block->text);
        next = block->next;
        free(block->text);
        free(block);
    }
    connection.output.head = connection.output.tail = 0;
}

static void print_sky(void)
{
    printf("\t%d %d\t", moontype, weather_info.sunlight);
}

/* The date and the sky of a server that starts now, and in which pulse of the hour it does. The running
 * one stays as it is. */
static void print_a_start(void)
{
    struct time_info_data running = time_info;
    struct weather_data weather = weather_info;
    struct timeval second = started;
    unsigned char moon = moontype;
    int into = pulse;

    reset_time();
    print_date(&time_info);
    print_sky();
    printf("%d\t", pulse);
    started = second;
    pulse = into;
    time_info = running;
    weather_info = weather;
    moontype = moon;
}

static void print_state(void)
{
    static char nothing[] = "";
    long drawn = chance.drawn;
    unsigned long long state = chance.state;
    int library = chance.library;

    printf("=\t%ld\t", (long)now);
    print_date(&time_info);
    print_sky();
    chance.first = chance.last = chance.library = 0;
    print_a_start();
    chance.state = state;
    chance.library = library;
    printf("%d %d %d\t", weather_info.pressure, weather_info.change, weather_info.sky);
    printf("%d %d %d %d %d\t", DISASTER, DISASTERNUM, PIRATEQST, PIRATE, PIRATENUM);
    printf("%d\t%d\t%ld\t", CASINO_BANK, way() != 0, drawn);
    told(1);
    putchar('\t');
    /* Before the calendar began it would read outside the names of the months. */
    if (time_info.month >= 0 && time_info.day >= 0 && time_info.hours >= 0)
        do_time(&player, nothing, 0);
    told(1);
    putchar('\n');
}

static void start(long at, unsigned long long seed, int library)
{
    now = at;
    chance.library = library;
    if (library) {
        srandom(at);
        init_mm();
    }
    chance.first = chance.last = 0;
    chance.state = seed;
    chance.drawn = 0;
    DISASTER = DISASTERNUM = PIRATEQST = PIRATE = PIRATENUM = 0;
    CASINO_BANK = 300000;
    if (way()) {
        FREE(real_roomp(PIER)->dir_option[1]);
        real_roomp(PIER)->dir_option[1] = 0;
    }
    told(0);
    reset_time();
    told(0);
    print_state();
}

/* A game hour passes. The rest of the line has the numbers that come first. */
static void hour(char *numbers)
{
    char *number;

    chance.first = chance.last = 0;
    chance.drawn = 0;
    for (number = strtok(numbers, " "); number; number = strtok(0, " ")) {
        if (chance.last == sizeof(chance.given) / sizeof(chance.given[0]))
            abort();
        chance.given[chance.last++] = atol(number);
    }
    now += SECS_PER_MUD_HOUR;
    weather_and_time(1);
    print_state();
}

/* Without them, a god has purged them (purge_one_room in act.wizard.c). */
static void set_pier(int there)
{
    static const int rooms[] = { PIER, 525, 527, 529 };
    struct room_data *room;
    unsigned i;

    for (i = 0; i < sizeof(rooms) / sizeof(rooms[0]); i++) {
        room = real_roomp(rooms[i]);
        if (there && !room) {
            CREATE(room, struct room_data, 1);
            room_enter(rooms[i], room);
        } else if (!there && room) {
            room_remove(rooms[i]);
        }
    }
}

int main(void)
{
    char line[1024], command[16];
    struct time_info_data passed;
    int read;

    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    array_init(&character_list, 2, 1);
    array_insert(&character_list, &monster);
    array_insert(&character_list, &player);
    room_enter(OUTSIDE_ROOM, &outside);
    obj_index = &item;
    player.in_room = monster.in_room = OUTSIDE_ROOM;
    player.desc = &connection;
    connection.character = &player;
    list_push(&descriptor_list, &connection.link);

    while (fgets(line, sizeof(line), stdin)) {
        line[strcspn(line, "\n")] = 0;
        if (sscanf(line, "%15s %n", command, &read) != 1)
            return 2;
        char *rest = line + read;
        long number = atol(rest);
        if (!strcmp(command, "start")) {
            char *seed = strchr(rest, ' ');
            if (!seed)
                return 2;
            start(number, strtoull(seed, 0, 10), 0);
        } else if (!strcmp(command, "serve")) {
            start(number, 0, 1);
        } else if (!strcmp(command, "old-way")) {
            struct room_data *pier = real_roomp(PIER);
            if (!pier || way())
                return 2;
            pier->dir_option[1] = &old_way;
            hour(rest);
            if (way() == &old_way)
                pier->dir_option[1] = 0;
        } else if (!strcmp(command, "hour")) {
            hour(rest);
        } else {
            printf("=");
            if (!strcmp(command, "disaster")) {
                DISASTER = number;
            } else if (!strcmp(command, "number") || !strcmp(command, "range")) {
                int from, to;
                if (sscanf(rest, "%d %d", &from, &to) != 2)
                    return 2;
                printf("\t%d", *command == 'n' ? ::number(from, to) : number_range(from, to));
            } else if (!strcmp(command, "pirates")) {
                PIRATEQST = number;
            } else if (!strcmp(command, "sky")) {
                weather_info.sky = number;
            } else if (!strcmp(command, "weather")) {
                told(0);
                cast_control_weather(50, &player, rest, SPELL_TYPE_SPELL, 0, 0);
                putchar('\t');
                told(1);
            } else if (!strcmp(command, "pier")) {
                rooms_alone = number == 2;
                set_pier(number);
            } else if (!strcmp(command, "age")) {
                time_t running = now;
                char *at = strchr(rest, ' ');
                if (!at)
                    return 2;
                player.player.time.birth = number;
                now = atol(at);
                passed = age(&player);
                now = running;
                putchar('\t');
                print_date(&passed);
            } else if (!strcmp(command, "played")) {
                passed = real_time_passed(number, 0);
                putchar('\t');
                print_date(&passed);
            } else {
                return 2;
            }
            putchar('\n');
        }
        fflush(stdout);
    }
    return 0;
}
