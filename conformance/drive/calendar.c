/* The game's clock without the rest of the game loop: this program is linked with the
 * server's own objects (compile::driver) and has nothing in it that decides a date.
 *
 *   calendar HOURS TIME...
 *
 * For each TIME, in Unix seconds, it starts the calendar as a server that starts then
 * (reset_time in db.c), and lets HOURS game hours pass as the game loop does
 * (weather_and_time in weather.c). It prints a line for the start and one for each hour,
 * with a tab between the parts:
 *
 *   the Unix time
 *   the date of the running server: hour, day, month and year, as numbers
 *   the date of a server that starts at that time
 *   the stage of the moon in the running server
 *   what a player who stands outside was told in that hour
 *   what `time` then tells them
 *
 * In the last two, a | stands for the end of a line. */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "array.h"

#ifndef __THROW
#define __THROW
#endif

/* The game calls this instead of the C library's. */
static time_t now;

time_t time(time_t *out) __THROW
{
    if (out)
        *out = now;
    return now;
}

void reset_time(void);

/* The world: a room, and an item, so that the game can look for the plants that grow. */
static struct room_data outside;
static struct index_data item;
static struct char_data player;
static struct descriptor_data connection;

/* What the player was told since the last call. */
static void print_told(void)
{
    struct txt_block *block, *next;
    const char *c;

    for (block = connection.output.head; block; block = next) {
        for (c = block->text; *c; c++)
            if (*c != '\r')
                putchar(*c == '\n' ? '|' : *c);
        next = block->next;
        free(block->text);
        free(block);
    }
    connection.output.head = connection.output.tail = 0;
}

static void print_date(const struct time_info_data *date)
{
    printf("%d %d %d %d\t", date->hours, date->day, date->month, date->year);
}

/* The date of a server that starts now. The running one stays as it is. */
static struct time_info_data date_at_a_start(void)
{
    struct time_info_data running = time_info, date;
    struct weather_data weather = weather_info;
    unsigned char moon = moontype;

    reset_time();
    date = time_info;
    time_info = running;
    weather_info = weather;
    moontype = moon;
    return date;
}

static void print_hour(void)
{
    struct time_info_data start = date_at_a_start();
    static char nothing[] = "";

    printf("%ld\t", (long)now);
    print_date(&time_info);
    print_date(&start);
    printf("%d\t", moontype);
    print_told();
    putchar('\t');
    do_time(&player, nothing, 0);
    print_told();
    putchar('\n');
    fflush(stdout); /* so that a crash comes after the hours before it */
}

int main(int argc, char **argv)
{
    int i, hour, hours = argc > 1 ? atoi(argv[1]) : 0;

    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    room_enter(1, &outside);
    obj_index = &item;
    player.in_room = 1;
    player.desc = &connection;
    connection.character = &player;
    list_push(&descriptor_list, &connection.link);

    for (i = 2; i < argc; i++) {
        now = atol(argv[i]);
        reset_time();
        print_hour();
        for (hour = 0; hour < hours; hour++) {
            now += SECS_PER_MUD_HOUR;
            weather_and_time(1);
            print_hour();
        }
    }
    return 0;
}
