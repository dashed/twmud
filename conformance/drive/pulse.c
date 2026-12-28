/* The server's main loop, game_loop in main.c, without the rest of the game: this program is
 * linked with the server's own objects (compile::driver), among them events.c, list.c, comm.c and
 * gmcp.c. It has nothing in it that decides what is done in a pulse, which timer is due, or whose
 * turn it is. All that the loop calls for the rest of the game says here that it was called.
 *
 * It reads a command from each line. Between two pulses, these are
 *
 *   start PULSE TIME   a server that has just started, at this pulse of the hour and Unix time,
 *                      with two players, 1 and 2, of whom 2 has connected later
 *   phases 0|1         say what the loop does too, and not only which timers go off
 *   beat TIME          the next pulse begins at this time
 *
 * and at any time
 *
 *   queue N WHEN       a timer with this number, for a pulse of the hour (event_queue_pulse)
 *   clock N WHEN       the same for a Unix time (event_queue_real)
 *   cancel N           take one back (event_cancel, which frees it)
 *   waiting            answers with all that wait, by their numbers: those for a pulse, from
 *                      this one on, then a / and those for a time, as they are in their lists
 *   type WHO NUMBER    this player has typed a line
 *   delay WHO PULSES   the player has to wait before the next command (WAIT_STATE)
 *   stops WHO          the client of this player reads nothing any more,
 *   reads WHO          and now it reads again
 *   flood WHO          the game writes 1,000 texts of 1,000 bytes to this player, whose client reads
 *                      them after that (write_to_descriptor): answers with how many bytes came,
 *                      and how often the game was told that something was wrong
 *   callers            somebody connects to the game (new_descriptor), and somebody to the who list
 *                      on the next port (whod_loop), and then the same once more after a god has
 *                      used `slownames`: answers with how many names were looked up each time
 *                      and when full, then the refusal byte count and each byte received
 *   s_reset 0     a druid starts to wait, in a room that can be removed and rebuilt.
 *                 With 1, keep its registration by mistake. 2 and 3 set up a room spell
 *                 and an aura. 4 waits for an ambush by the clock. The other s_ lines are steps of
 *                 Spell in room_magic.spock,
 *                 including steps while s_begin is on the stack.
 *   renew TIMES        a spell with a timer starts, and starts it again so many times: answers
 *                      with how many labels that took (spell_events.c)
 *   ends               what a spell does in its turn ends it, as when it takes the one who cast it
 *                      out of the game, and it asks for its next turn all the same: answers with how
 *                      often its memory was given back in that turn, and how often after it, and how
 *                      many timers wait then
 *
 * The answer is `done` if nothing else is said above. The answer to `beat` is what the game is
 * asked for first:
 *
 *   phase NAME PULSE        a part of the pulse, at this pulse of the hour
 *   player NAME WHO WHAT    a part of it for one player. WHAT is the line for `Commands`, or else 0
 *   fired N PULSE TIME      a timer goes off, and is told this time
 *
 * What the game does then are the next commands. For a timer one of them may be
 *
 *   again N WHEN       queue the one that has gone off once more, as N, in the same memory
 *
 * The answer to `go` is the next thing, or `over`. */

#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

static int ready(fd_set *input, fd_set *output, fd_set *gone);

/* What the loop calls, and what is called instead. */
#define select(n, input, output, gone, timeout) ready(input, output, gone)
#define whod_loop noted_whod_loop
#define gmcp_boot noted_gmcp_boot
#define new_descriptor noted_new_descriptor
#define process_input noted_process_input
#define typed_line noted_typed_line
#define process_output noted_process_output
#define gmcp_update noted_gmcp_update
#define player_prompt noted_player_prompt
#define close_socket noted_close_socket
#define weather_and_time noted_weather_and_time
#define give_regens noted_give_regens
#define beware_lightning noted_beware_lightning
#define event_process noted_event_process
#define check_mobile_activity noted_check_mobile_activity
#define zone_update noted_zone_update
#define drain_life_pulse noted_drain_life_pulse
#define oprog_random_trigger noted_oprog_random_trigger
#define rprog_random_trigger noted_rprog_random_trigger
#define perform_violence noted_perform_violence
#define auction_update noted_auction_update
#define vote_update noted_vote_update
#define free_the_gone noted_free_the_gone
#define main server_main
#include "main.c"
#undef main
#include "act.h"
#include "spell_events.h"
#include "spells.h"
#undef gmcp_update
#undef event_process
#undef free_the_gone

#ifndef __THROW
#define __THROW
#endif

extern list_head pulse_events[PULSE_PER_MUD_HOUR], real_events;
int gmcp_update(struct descriptor_data *d);
void event_process(int pulse);
void free_the_gone(void);

static time_t now;

/* The game calls this instead of the C library's. */
time_t time(time_t *out) __THROW
{
    if (out)
        *out = now;
    return now;
}

struct timer {
    event_t event;
    int number;
};

/* Those that wait, by their numbers. */
static struct timer *timers[1 << 16];
/* The one that has gone off, until its handler returns or queues it again. */
static struct timer *fired;

/* The two players, or 0 for one whose connection the loop has closed; and the other ends of their
 * connections. */
static struct descriptor_data *players[3];
static int clients[3];
/* Whose command is carried out. */
static struct descriptor_data *acting;
/* It fights, and waits before it does so again. */
static struct char_data *monster;
static int waited;

/* Whether the parts of a pulse are to be said. */
static int phases;
/* Whether a pulse has begun. */
static int running;
/* Whether the memory of those who have left was given back in this pulse. That is the last thing in
 * it: until then somebody may still look at them. The main loop is the only one who does it, so
 * this is where it shows that it does. */
static int given_back;

static void obey(const char *end);

/* ---- What the loop asks for ------------------------------------------------------------------ */

static void given_back_is(int expected)
{
    if (given_back == expected)
        return;
    fprintf(stderr, "pulse: whoever has left is %s\n",
            expected ? "still there after the pulse" : "freed before the pulse is over");
    exit(1);
}

void noted_free_the_gone(void)
{
    given_back_is(0);
    free_the_gone();
    given_back = 1;
}

static void phase(const char *name)
{
    if (!phases)
        return;
    printf("phase %s %d\n", name, pulse);
    obey("go");
}

/* The loop itself lets the monsters recover, and calls nothing for it. So this comes before
 * whatever it calls next. */
static void heartbeat(const char *name)
{
    given_back_is(0);
    if (monster->fight_delay != waited) {
        waited = monster->fight_delay;
        phase("MonstersRecover");
    }
    if (name)
        phase(name);
}

static void part(const char *name, struct descriptor_data *whose, const char *what)
{
    if (!phases)
        return;
    printf("player %s %d %s\n", name, whose == players[1] ? 1 : 2, what);
    obey("go");
}

void noted_weather_and_time(int mode) { heartbeat("Hour"); }
void noted_give_regens(int pulse) { heartbeat("Regeneration"); }
void noted_beware_lightning(void) { heartbeat("Lightning"); }
void noted_check_mobile_activity(int pulse) { heartbeat("Monsters"); }
void noted_zone_update(void) { heartbeat("Zones"); }
void noted_drain_life_pulse(int pulse) { heartbeat("DrainedLife"); }
void noted_oprog_random_trigger() { heartbeat("ItemPrograms"); }
void noted_rprog_random_trigger() { heartbeat("RoomPrograms"); }
void noted_perform_violence(int pulse) { heartbeat("Fights"); }
void noted_auction_update(void) { heartbeat("Auction"); }
void noted_vote_update(void) { heartbeat("Vote"); }
void noted_event_process(int pulse)
{
    heartbeat(0);
    event_process(pulse);
}

void noted_gmcp_boot(void) {}
int noted_new_descriptor(int s) { phase("Connections"); return 0; }
int noted_process_input(struct descriptor_data *d) { part("Input", d, "0"); return 0; }
int noted_process_output(struct descriptor_data *d) { part("Output", d, "0"); return 1; }
void noted_player_prompt(struct descriptor_data *d) { part("Prompts", d, "0"); }
void noted_typed_line(struct char_data *ch, char *line)
{
    part("Commands", ch->desc, line);
}
int noted_gmcp_update(struct descriptor_data *d)
{
    part("Changes", d, "0");
    return gmcp_update(d);
}
void noted_close_socket(struct descriptor_data *d, int show)
{
    int who = d == players[1] ? 1 : 2;

    part("Closed", d, "0");
    list_delete(&descriptor_list, &d->link);
    close(d->descriptor);
    close(clients[who]);
    FREE(d->character);
    FREE(d);
    players[who] = 0;
}

/* Somebody new is there, whose socket is 0 here, and all are heard and can be written to. The
 * other call only sleeps. */
static int ready(fd_set *input, fd_set *output, fd_set *gone)
{
    int i;

    if (!input)
        return 0;
    FD_ZERO(gone);
    FD_SET(0, input);
    for (i = 1; i <= 2; i++) {
        if (players[i]) {
            FD_SET(players[i]->descriptor, input);
            FD_SET(players[i]->descriptor, output);
        }
    }
    return 1;
}

/* The top of the loop. */
void noted_whod_loop(void)
{
    if (running) {
        given_back_is(1);
        printf("over\n");
    }
    given_back = 0;
    obey("beat");
    running = 1;
}

/* ---- What the lines ask for ------------------------------------------------------------------ */

static int handler(event_t *event, long told)
{
    fired = (struct timer *)event;
    printf("fired %d %d %ld\n", fired->number, pulse, told);
    timers[fired->number] = 0;
    obey("go");
    if (fired)
        event_free(&fired->event);
    fired = 0;
    return 1;
}

static void queue(event_t *(*queue_it)(event_t *, long, event_func, char *),
                  struct timer *timer, long number, long when, const char *tag)
{
    timer->number = number;
    timers[number] = timer;
    queue_it(&timer->event, when, handler, (char *)tag);
}

static void print_list(list_head *list)
{
    list_element *each;

    for (each = list->first; each; each = each->next)
        printf(" %d", ((struct timer *)each)->number);
}

static void print_waiting(void)
{
    int i;

    for (i = 0; i < PULSE_PER_MUD_HOUR; i++)
        print_list(&pulse_events[next_pulse(i)]);
    printf(" /");
    print_list(&real_events);
    printf("\n");
}

static void connect(int who)
{
    int ends[2];
    struct descriptor_data *d;

    if (socketpair(AF_UNIX, SOCK_STREAM, 0, ends) < 0 ||
        fcntl(ends[0], F_SETFL, O_NONBLOCK) < 0 || fcntl(ends[1], F_SETFL, O_NONBLOCK) < 0)
        exit(3);
    CREATE(d, struct descriptor_data, 1);
    CREATE(d->character, struct char_data, 1);
    d->character->desc = d;
    d->character->specials.was_in_room = NOWHERE;
    d->descriptor = ends[0];
    d->connected = CON_PLYNG;
    d->wait = 1; /* new_descriptor in comm.c */
    /* Something to read, for the output and the prompt. */
    write_to_q("text", &d->output);
    list_push(&descriptor_list, &d->link);
    clients[who] = ends[1];
    players[who] = d;
}

static void start(long at, long time)
{
    unsigned i;

    for (i = 0; i < sizeof(timers) / sizeof(timers[0]); i++)
        if (timers[i])
            event_cancel(&timers[i]->event, 1);
    memset(timers, 0, sizeof(timers));
    event_init();
    pulse = at;
    now = time;
    running = 0;
    phases = 0;
    for (i = 1; i <= 2; i++)
        if (players[i])
            noted_close_socket(players[i], 0);
    for (i = 1; i <= 2; i++)
        connect(i);
    monster->fight_delay = waited = 1 << 30;
}

/* The socket is full, and the server keeps a byte for this client. */
static void stops(int who)
{
    struct descriptor_data *d = players[who];
    static const char bytes[4096] = "";

    while (write(d->descriptor, bytes, sizeof(bytes)) > 0 || write(d->descriptor, bytes, 1) > 0)
        ;
    d->gmcp.waiting[0] = 0;
    d->gmcp.waiting_from = 0;
    d->gmcp.waiting_to = 1;
}

static void reads(int who)
{
    char bytes[4096];

    while (read(clients[who], bytes, sizeof(bytes)) > 0)
        ;
}

static void flood(int who)
{
    static char text[1001], bytes[4096];
    long came = 0, got;
    int i, wrong = 0;

    memset(text, '.', 1000);
    for (i = 0; i < 1000; i++)
        wrong += write_to_descriptor(players[who]->descriptor, text) < 0;
    while ((got = read(clients[who], bytes, sizeof(bytes))) > 0)
        came += got;
    printf("%ld %d\n", came, wrong);
}

/* The server calls this instead of the C library's, which waits for the name server. */
static int looked_up;

struct hostent *gethostbyaddr(const void *, socklen_t, int)
{
    looked_up++;
    return 0;
}

/* Somebody connects to where this socket listens. */
static int caller(int listens)
{
    struct sockaddr_in at;
    socklen_t size = sizeof(at);
    int s = socket(AF_INET, SOCK_STREAM, 0);

    if (getsockname(listens, (struct sockaddr *)&at, &size) < 0
        || connect(s, (struct sockaddr *)&at, size) < 0)
        abort();
    return s;
}

#undef whod_loop
#undef new_descriptor
void whod_loop(void);
int new_descriptor(int s);

/* Turn one person away while lookups are on. Read through the close. */
static void full_game(void)
{
    int game = init_socket(0);
    int client = caller(game);
    int limit = avail_descs;
    long before = bytes_written;
    struct timeval stop = { 2, 0 };
    unsigned char byte;
    ssize_t got;

    if (setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, &stop, sizeof(stop)) < 0)
        exit(3);
    looked_up = 0;
    avail_descs = maxdesc + 1;
    new_descriptor(game);
    avail_descs = limit;
    printf("%d %ld", looked_up, bytes_written - before);
    while ((got = read(client, &byte, 1)) == 1)
        printf(" %u", (unsigned)byte);
    if (got < 0)
        exit(3);
    printf("\n");
    close(client);
    close(game);
}

static void callers(void)
{
    static char nothing[] = "";
    int i, game, who, client;

    for (i = 0; i < 2; i++) {
        looked_up = 0;
        game = init_socket(0);
        client = caller(game);
        new_descriptor(game);
        printf("%d ", looked_up);
        close(client);
        close(game);

        looked_up = 0;
        /* whod.c does not say which socket it has: it gets the lowest number that is free. Its
         * port is the one after this, so 0, and the system picks one. */
        who = dup(0);
        close(who);
        init_whod(-1);
        client = caller(who);
        whod_loop();
        printf("%d ", looked_up);
        close(client);
        close_whod();
        if (i)
            full_game();
        do_slownames(monster, nothing, 0);
    }
}

static int renew(int times)
{
    struct spevent_type *spell = spevent_new();
    char *label;
    int labels = 1;

    spell->is_pulse = 1;
    spell->duration = 1;
    spevent_start(spell);
    for (; times > 0; times--) {
        label = spell->timer.tag;
        event_cancel(&spell->timer, 0); /* it goes off */
        spevent_renew(spell);
        labels += spell->timer.tag != label;
    }
    spevent_destroy(spell);
    return labels;
}

/* How often the memory of a spell was given back, in its turn and after it. */
static int freed[2], in_turn;

static int noted_free(event_t *, long)
{
    freed[!in_turn]++;
    return 0;
}

static int ends_itself(event_t *event, long)
{
    struct spevent_type *spell = (struct spevent_type *)event;

    in_turn = 1;
    spevent_destroy(spell);
    spevent_renew(spell, 1);
    in_turn = 0;
    return 1;
}

static void ends(void)
{
    struct spevent_type *spell = spevent_new();
    list_element *each;
    int waiting = 0;

    spell->is_pulse = 1;
    spell->duration = 1;
    spell->expire_func = (event_func)ends_itself;
    spell->free_func = (event_func)noted_free;
    spevent_start(spell);
    pulse = next_pulse(1);
    event_process(pulse);
    for (int i = 0; i < PULSE_PER_MUD_HOUR; i++)
        for (each = pulse_events[i].first; each; each = each->next)
            waiting++;
    printf("%d %d %d\n", freed[0], freed[1], waiting);
}

/* The callback itself reads the steps between begin and finish. The real loop
   took the timer out of its list and gives it back after this returns. */
static struct char_data druid;
static struct room_data origin, replacement, *standing;
static int present, forest, ambush;
enum watching { watches_wait, keeps_link, watches_forest, watches_aura, watches_ambush };
static event_func check_origin;

static void spell_state(void)
{
    /* Only the forest itself shows on the room. */
    int grows = spevent_on_room(&origin, SPELL_ENFOREST, NULL) != NULL;
    if (grows != (forest && origin.sp_list) || spevent_on_room(&origin, SKILL_FIRE_AURA, NULL)
        || spevent_on_room(&origin, SKILL_GROUP_ATTACK, NULL))
        exit(2);
    printf("%d %d %d %d %d %d %d %d\n",
           standing == &origin, standing == &replacement, present, origin.sp_list != NULL,
           (ambush ? real_events : pulse_events[next_pulse(1)]).first != NULL,
           in_turn, druid.sp_list == NULL,
           freed[0] + freed[1]);
}

static int spell_turn(event_t *event, long now)
{
    in_turn = 1;
    spell_state();
    obey("s_finish");
    if (druid.sp_list) {
        if (check_origin)
            check_origin(event, now);
        else
            spevent_renew(druid.sp_list->sp_event);
    }
    in_turn = 0;
    return 0;
}

static void spell_step(const char *action, int kind)
{
    if (!strcmp(action, "reset")) {
        spevent_remove_all_char(&druid);
        event_init();
        pulse = freed[0] = freed[1] = 0;
        present = 1;
        standing = &origin;
        druid.in_room = origin.number = replacement.number = 1531;
        struct spevent_type *spell = spevent_new();
        forest = kind == watches_forest;
        ambush = kind == watches_ambush;
        spell->type = ambush ? SKILL_GROUP_ATTACK :
                      kind == watches_aura ? SKILL_FIRE_AURA : SPELL_ENFOREST;
        spell->caster = &druid;
        spell->is_pulse = !ambush;
        spell->free_func = noted_free;
        spevent_depend_char(spell, &druid);
        check_origin = NULL;
        if (kind == watches_wait || kind == keeps_link || ambush) {
            spevent_wait_for_others(spell, &origin);
            check_origin = spell->expire_func;
            spell->expire_func = spell_turn;
        } else {
            /* Only the lifetime of the event. gods.rs checks the actual spells. */
            spell->duration = 1;
            spell->expire_func = spell_turn;
            if (forest) {
                spell->in_room = origin.number;
                spevent_depend_room(spell, &origin);
            } else {
                spevent_origin(spell, &origin);
            }
            spevent_start(spell);
        }
    } else if (!strcmp(action, "begin")) {
        if (ambush) {
            /* The first pulse before the second changes must not take it. */
            pulse = next_pulse(1);
            event_process(pulse);
            now++;
        }
        pulse = next_pulse(1);
        event_process(pulse);
    } else if (!strcmp(action, "expire")) {
        spevent_destroy(druid.sp_list->sp_event);
    } else if (!strcmp(action, "lose_caster")) {
        present = 0;
        spevent_remove_all_char(&druid);
    } else if (!strcmp(action, "lose_room")) {
        standing = NULL;
        druid.in_room = NOWHERE;
        if (kind != keeps_link)
            spevent_remove_all_room(&origin);
    } else if (!strcmp(action, "rebuild")) {
        standing = &replacement;
        druid.in_room = replacement.number;
    } else {
        exit(2);
    }
    spell_state();
}

/* Do what the lines ask for, until one says this. */
static void obey(const char *end)
{
    char line[128], command[16];
    long number, when;

    for (fflush(stdout); fgets(line, sizeof(line), stdin); fflush(stdout)) {
        struct timer *made;

        number = when = 0;
        if (sscanf(line, "%15s %ld %ld", command, &number, &when) < 1)
            exit(2);
        if (!strcmp(command, end)) {
            if (!strcmp(end, "beat"))
                now = number;
            return;
        }
        if (!strncmp(command, "s_", 2)) {
            spell_step(command + 2, number);
            continue;
        }
        if (!strcmp(command, "waiting")) {
            print_waiting();
            continue;
        }
        if (!strcmp(command, "flood")) {
            flood(number);
            continue;
        }
        if (!strcmp(command, "callers")) {
            callers();
            continue;
        }
        if (!strcmp(command, "renew")) {
            printf("%d\n", renew(number));
            continue;
        }
        if (!strcmp(command, "ends")) {
            ends();
            continue;
        }
        if (!strcmp(command, "queue")) {
            CREATE(made, struct timer, 1);
            queue(event_queue_pulse, made, number, when, "a timer");
        } else if (!strcmp(command, "clock")) {
            CREATE(made, struct timer, 1);
            queue(event_queue_real, made, number, when, "a timer");
        } else if (!strcmp(command, "again")) {
            queue(event_queue_pulse, fired, number, when, 0);
            fired = 0;
        } else if (!strcmp(command, "cancel")) {
            event_cancel(&timers[number]->event, 1);
            timers[number] = 0;
        } else if (!strcmp(command, "type")) {
            sprintf(line, "%ld", when);
            write_to_q(line, &players[number]->input);
        } else if (!strcmp(command, "delay")) {
            players[number]->wait = when;
        } else if (!strcmp(command, "stops")) {
            stops(number);
        } else if (!strcmp(command, "reads")) {
            reads(number);
        } else if (!strcmp(command, "start")) {
            start(number, when);
        } else if (!strcmp(command, "phases")) {
            phases = number;
        } else {
            exit(2);
        }
        printf("done\n");
    }
    exit(0);
}

int main(void)
{
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    CREATE(monster, struct char_data, 1);
    monster->specials.mob_act = ACT_ISNPC;
    array_insert(&character_list, monster);
    game_loop(0);
    return 0;
}
