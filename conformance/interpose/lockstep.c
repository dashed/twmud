/* Loaded into the server (interpose.h), to run it one pulse at a time and to make two runs with
 * the same input the same. src/lockstep.rs is the other end. The observed
 * test build calls the clock directly. Its 'seed N' and 'more N' request N
 * native uint32_t values on the same host. A 'direct' draw names its caller.
 *
 * INVENTORY_ONLY    record command entries without a harness, using the ordinary clock and draws
 * LOCKSTEP_SOCKET   the harness listens here for a history
 * LOCKSTEP_TIME     the Unix time at which the server starts. Each pulse adds a quarter of a
 *                   second, and nothing else does.
 * LOCKSTEP_SEED     where random() and rand() start from. The server's other generator
 *                   (xrand.c) starts from the time.
 * LOCKSTEP_SECOND   where that one keeps its state: the address of rgiState in the program
 * LOCKSTEP_COUNTS   what the program counts by itself, each as ADDRESS:HOW_MANY of 64 bits
 * LOCKSTEP_FAULT    a defect to make on purpose: see `fault` below
 *
 * game_loop in src/main.c looks at all connections with a select that does not wait, sleeps in
 * a select without descriptors, and then does the work of a pulse. This stops the server just
 * before it looks, so everything that the harness sends while the server is stopped belongs to
 * the pulse that follows. The server says what has happened since the last stop:
 *
 *   between FROM TO             the bounds of the next number, if asked.cc is loaded, too, and
 *                               the server names any
 *   draw VALUE CALLER...        a number from random() or rand(), as it was before the bounds,
 *                               and the addresses in the program that it was drawn from, the
 *                               innermost first
 *   drew VALUE CALLER...        the same for the other generator, between its bounds
 *   connection WRITTEN READ OPEN   for each one, in the order in which the harness made them:
 *                               how much the server has written there and read from there in
 *                               all, and whether it is open
 *   second STATE                a hash of the state of the other generator
 *   counts NUMBER...            what LOCKSTEP_COUNTS names, in that order
 *   stop                        or `end`, when the server exits
 *
 * and goes on when it reads
 *
 *   go PORT:BYTES[!]...         for each connection, its client port, how much it has sent
 *                               in all, and ! if the client has hung up
 *
 * What a client has sent may still be on its way when the harness says `go`. So the server
 * looks only when all of it is there, and when it can write to every connection.
 *
 * Others may connect too, such as a test process that looks for a free port. The server does
 * not see them: this library takes each connection first, and hangs up on whoever is not in the
 * list. spec/lockstep.spock shows what goes wrong otherwise. */

#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#ifdef OBSERVED_GAME
/* The copy linked for a history calls these entries directly. */
#include "history.h"
#include <stdint.h>
#define HISTORY_ENTRY
#define REAL(f) f
#else
#include <execinfo.h>
#include <link.h>
#include "interpose.h"
#define HISTORY_ENTRY static
#endif

enum { MAX_CONNECTIONS = 64, CALLERS = 2, PULSES_PER_SECOND = 4, PATIENCE_MS = 20000 };

static FILE *to_harness, *from_harness;
static unsigned long pulse;
static time_t start;
static const int *second; /* rgiState */
enum { SECOND_LENGTH = 2 + 55 };
static struct {
    const unsigned long *at;
    int length;
} counts[4];
#ifndef OBSERVED_GAME
static unsigned seed;
static ElfW(Addr) program, program_end;
#endif

static struct {
    int fd;
    int open;
    unsigned long read, written;
} connections[MAX_CONNECTIONS + 1];
static int connected;

/* The connection that the server is about to accept, and where it comes from. */
static int arriving = -1;
static struct sockaddr_in arriving_from;

/* A defect to make once, at the first chance from PULSE on, for the tests that must find it:
 *   draw PULSE                  a random number is drawn twice
 *   deliver PULSE FROM TO TEXT  a write to connection FROM with TEXT in it goes to TO
 *   save PULSE PATH OFFSET      a bit of the byte at OFFSET in a save changes as it becomes PATH
 *   lose PULSE PATH             a save is deleted as soon as it has become PATH
 *   crash PULSE                 SIGSEGV */
static struct {
    char kind[10], path[200], text[200];
    unsigned long pulse;
    int from, to;
    long offset;
} fault;

static _Noreturn void give_up(const char *what)
{
    fprintf(stderr, "lockstep: pulse %lu: %s\n", pulse, what);
    _exit(1);
}

#ifndef OBSERVED_GAME
static int range_of(struct dl_phdr_info *info, size_t size, void *unused)
{
    (void)size, (void)unused;
    program = info->dlpi_addr;
    for (int i = 0; i < info->dlpi_phnum; i++)
        if (info->dlpi_phdr[i].p_type == PT_LOAD)
            program_end = program + info->dlpi_phdr[i].p_vaddr + info->dlpi_phdr[i].p_memsz;
    return 1; /* the program comes first */
}
#endif

static void read_fault(void)
{
    const char *text = getenv("LOCKSTEP_FAULT");
    int used = 0;
    if (!text) return;
    if (sscanf(text, "%9s %lu%n", fault.kind, &fault.pulse, &used) < 2) give_up("no such fault");
    text += used;
    if (!strcmp(fault.kind, "deliver"))
        sscanf(text, "%d %d %199[^\n]", &fault.from, &fault.to, fault.text);
    else
        sscanf(text, "%199s %ld", fault.path, &fault.offset);
}

#ifndef OBSERVED_GAME
static void read_counts(const char *text)
{
    unsigned long at;
    int used;
    for (int i = 0; text && sscanf(text, " %lx:%d%n", &at, &counts[i].length, &used) == 2; i++) {
        if (i == sizeof counts / sizeof *counts - 1) give_up("too many counts");
        counts[i].at = (const unsigned long *)(program + at);
        text += used;
    }
}
#endif

/* Whether to make a fault of this kind now. It is made once. */
static int make(const char *kind, int here)
{
    if (!here || pulse < fault.pulse || strcmp(fault.kind, kind) != 0) return 0;
    fault.kind[0] = 0;
    return 1;
}

#ifdef OBSERVED_GAME
static int entries_only;
int watching_entries_only(void) { return entries_only; }
#endif

__attribute__((constructor)) static void set_up(void)
{
    const char *path = getenv("LOCKSTEP_SOCKET");
    struct sockaddr_un address = {.sun_family = AF_UNIX};
#ifdef OBSERVED_GAME
    if (getenv("INVENTORY_ONLY")) {
        if (path || !getenv("INVENTORY_HANDLED") || !getenv("INVENTORY_MONSTERS"))
            give_up("a command watch needs both entry files and no history");
        entries_only = 1;
    }
#endif
    if (!path) return;
    start = atol(getenv("LOCKSTEP_TIME"));
#ifdef OBSERVED_GAME
    extern unsigned long cpp_position_calls;
    second = observed_state();
    counts[0].at = &cpp_position_calls;
    counts[0].length = 1;
#else
    const char *state = getenv("LOCKSTEP_SECOND");
    void *warm[1];
    seed = strtoul(getenv("LOCKSTEP_SEED"), 0, 10);
    dl_iterate_phdr(range_of, 0);
    if (state) second = (const int *)(program + strtoul(state, 0, 16));
    read_counts(getenv("LOCKSTEP_COUNTS"));
    backtrace(warm, 1); /* the first call loads a library */
#endif
    read_fault();
    if (strlen(path) >= sizeof address.sun_path) give_up("socket name too long");
    snprintf(address.sun_path, sizeof address.sun_path, "%s", path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof address) != 0)
        give_up("no harness");
    /* High, so that the server's own descriptors have the numbers that they always have. */
    to_harness = fdopen(fcntl(fd, F_DUPFD_CLOEXEC, 200), "w");
    from_harness = fdopen(fcntl(fd, F_DUPFD_CLOEXEC, 200), "r");
    REAL(close)(fd);
    /* A save runs `cp` in a shell, which loads this library too. */
    unsetenv("LOCKSTEP_SOCKET");
}

static int connection_of(int fd)
{
    for (int i = 1; i <= connected; i++)
        if (connections[i].open && connections[i].fd == fd) return i;
    return 0;
}

static void report(const char *last)
{
    for (int i = 1; i <= connected; i++)
        fprintf(to_harness, "connection %lu %lu %d\n", connections[i].written,
                connections[i].read, connections[i].open);
    if (second) {
        unsigned long long hash = 14695981039346656037ULL;
        for (int i = 0; i < SECOND_LENGTH; i++)
            hash = (hash ^ (unsigned)second[i]) * 1099511628211ULL;
        fprintf(to_harness, "second %016llx\n", hash);
    }
    if (counts[0].at) {
        fprintf(to_harness, "counts");
        for (int i = 0; counts[i].at; i++)
            for (int n = 0; n < counts[i].length; n++)
                fprintf(to_harness, " %lu", counts[i].at[n]);
        fprintf(to_harness, "\n");
    }
    fprintf(to_harness, "%s\n", last);
    fflush(to_harness);
}

__attribute__((destructor)) static void at_exit(void)
{
    if (to_harness) report("end");
}

/* Wait until `fd` is ready for `events`, and has at least `bytes` to read. */
static void wait_for(int fd, short events, unsigned long bytes, const char *what)
{
    for (int waited = 0; waited < PATIENCE_MS; waited++) {
        struct pollfd p = {fd, events, 0};
        int there = 0;
        if (poll(&p, 1, 1) > 0 && (p.revents & events) == events &&
            (!bytes || (ioctl(fd, FIONREAD, &there) == 0 && (unsigned long)there >= bytes)))
            return;
        if (p.revents) usleep(1000); /* ready for something, but not for all of it */
    }
    give_up(what);
}

/* The close travels separately from the harness's go. Leave EOF for the game to read. */
static void wait_for_end(int fd)
{
    char byte;
    for (int waited = 0; waited < PATIENCE_MS; waited++) {
        ssize_t n = recv(fd, &byte, 1, MSG_PEEK | MSG_DONTWAIT);
        if (!n) return;
        if (n > 0 || (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR))
            give_up("expected the end of the client's input");
        usleep(1000);
    }
    give_up("a client did not hang up");
}

/* Take connections from the queue until the one from `port` comes. */
static void take_connection(int listener, unsigned port)
{
    int fd;

    for (;;) {
        socklen_t length = sizeof arriving_from;
        wait_for(listener, POLLIN, 0, "a connection did not come");
        arriving = REAL(accept)(listener, (struct sockaddr *)&arriving_from, &length);
        if (arriving < 0) continue; /* gone again */
        if (ntohs(arriving_from.sin_port) == port) break;
        REAL(close)(arriving);
    }
    if (connected == MAX_CONNECTIONS) give_up("too many connections");
    /* A god reads the number of a descriptor, so it must not depend on which other files are open. The server
       in Rust counts from here on, too: FIRST_NUMBER in game/src/session/mod.rs. */
    fd = fcntl(arriving, F_DUPFD, 40);
    if (fd < 0) give_up("a connection cannot have another number");
    REAL(close)(arriving);
    arriving = fd;
    connected++;
    connections[connected].fd = arriving;
    connections[connected].open = 1;
}

static void stop(int listener)
{
    char line[2048], *at;
    unsigned port;
    unsigned long bytes;
    int used;
    report("stop");
    if (!fgets(line, sizeof line, from_harness)) _exit(1); /* the harness is gone */
    if (!strcmp(line, "crash\n")) {
        pulse++;
        raise(SIGSEGV);
    }
    if (strncmp(line, "go", 2) != 0) give_up("not a `go`");
    at = line + 2;
    for (int i = 1; sscanf(at, " %u:%lu%n", &port, &bytes, &used) == 2; i++, at += used) {
        int gone = at[used] == '!';
        used += gone;
        if (i > connected) take_connection(listener, port);
        if (!connections[i].open) continue;
        if (bytes > connections[i].read)
            wait_for(connections[i].fd, POLLIN | POLLOUT, bytes - connections[i].read,
                     "what a client sent did not come");
        else
            wait_for(connections[i].fd, POLLOUT, 0, "a client does not read");
        if (gone && bytes == connections[i].read) wait_for_end(connections[i].fd);
    }
    pulse++;
    if (make("crash", 1)) raise(SIGSEGV);
}

HISTORY_ENTRY int my_select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout)
{
    int listener = -1, ready;
    if (!to_harness) return REAL(select)(n, r, w, e, timeout);
    if (!r || !w || !e) {
        /* The sleep, or the port where others can ask who plays: nobody does. */
        if (r) FD_ZERO(r);
        if (w) FD_ZERO(w);
        return 0;
    }
    for (int fd = 0; fd < n; fd++)
        if (FD_ISSET(fd, r) && !connection_of(fd)) listener = fd;
    stop(listener);
    ready = REAL(select)(n, r, w, e, timeout);
    FD_CLR(listener, r);
    if (arriving >= 0) FD_SET(listener, r);
    return ready;
}

HISTORY_ENTRY int my_gettimeofday(struct timeval *t, void *zone)
{
    if (!to_harness) return REAL(gettimeofday)(t, zone);
    t->tv_sec = start + pulse / PULSES_PER_SECOND;
    t->tv_usec = pulse % PULSES_PER_SECOND * (1000000 / PULSES_PER_SECOND);
    return 0;
}

HISTORY_ENTRY time_t my_time(time_t *out)
{
    time_t now = to_harness ? (time_t)(start + pulse / PULSES_PER_SECOND) : REAL(time)(0);
    if (out) *out = now;
    return now;
}

#ifndef OBSERVED_GAME
static void my_srandom(unsigned wanted) { REAL(srandom)(to_harness ? seed : wanted); }

static void my_srand(unsigned wanted) { REAL(srand)(to_harness ? seed : wanted); }
#endif

/* What asked.cc knows of the numbers that random() gives next. */
static struct {
    int known, from, to;
} bounds;

void draws_between(int from, int to)
{
    bounds.known = 1;
    bounds.from = from;
    bounds.to = to;
}

void draws_anything(void) { bounds.known = 0; }

static void say_drawn(const char *how, long value)
{
#ifdef OBSERVED_GAME
    if (bounds.known) fprintf(to_harness, "between %d %d\n", bounds.from, bounds.to);
    fprintf(to_harness, "%s %lx\n", how, value);
#else
    /* Two frames are of this library, two of asked.cc, and ASan's own `backtrace` adds more. */
    void *frames[CALLERS + 6];
    int count, callers = 0;
    count = backtrace(frames, CALLERS + 6);
    if (bounds.known) fprintf(to_harness, "between %d %d\n", bounds.from, bounds.to);
    fprintf(to_harness, "%s %lx", how, value);
    for (int i = 0; i < count && callers < CALLERS; i++) {
        ElfW(Addr) address = (ElfW(Addr))frames[i];
        if (address < program || address >= program_end) continue;
        /* The address is where the call returns to; one less is in the call. */
        fprintf(to_harness, " %lx", (unsigned long)(address - program - 1));
        callers++;
    }
    fprintf(to_harness, "\n");
#endif
}

void drew_second(int value, int from, int to)
{
    if (!to_harness) return;
    draws_between(from, to);
    say_drawn("drew", value);
    draws_anything();
}

#ifdef OBSERVED_GAME
/* The test's clock also supplies the bits of the game's library generator.
 * Ask for a block at a time. Announce a fresh seed even if a partial block
 * remains. The game still chooses the bounds and uses its own second source. */
enum { BLOCK = 512 };
static uint32_t bits[BLOCK];
static unsigned next_bit = BLOCK;
static int fresh;

int recording_entries(void) { return entries_only || (to_harness && pulse > 0); }

void reset_draws(unsigned unused)
{
    (void)unused;
    next_bit = BLOCK;
    fresh = 1;
}

long draw_for(const char *who)
{
    if (!to_harness) give_up("no input for a draw");
    if (make("draw", 1)) (void)draw_for(who);
    if (next_bit == BLOCK) {
        fprintf(to_harness, "%s %d\n", fresh ? "seed" : "more", BLOCK);
        if (fflush(to_harness) || fread(bits, sizeof *bits, BLOCK, from_harness) != BLOCK)
            give_up("no more random numbers");
        next_bit = 0;
        fresh = 0;
    }
    unsigned long value = bits[next_bit++];
    if (bounds.known) say_drawn("draw", value);
    else fprintf(to_harness, "direct %lx %s\n", value, who);
    return (long)value;
}
#else
static long drawn(long value)
{
    if (to_harness) say_drawn("draw", value);
    return value;
}

static long my_random(void)
{
    if (make("draw", to_harness != 0)) drawn(REAL(random)());
    return drawn(REAL(random)());
}

static int my_rand(void) { return (int)drawn(REAL(rand)()); }
#endif

HISTORY_ENTRY int my_accept(int s, struct sockaddr *address, socklen_t *length)
{
    int fd = arriving;
    if (!to_harness) return REAL(accept)(s, address, length);
    memcpy(address, &arriving_from, *length < sizeof arriving_from ? *length : sizeof arriving_from);
    *length = sizeof arriving_from;
    arriving = -1;
    return fd;
}

/* Only the clocked game. No name service outside the harness is involved. */
HISTORY_ENTRY struct hostent *my_gethostbyaddr(const void *address, socklen_t size, int kind)
{
    static char name[] = "caller.example.east.west.south.north.central.marketplace.sanctuary.example";
    static struct hostent reply = { .h_name = name };
    if (!to_harness) return REAL(gethostbyaddr)(address, size, kind);
    return &reply;
}

HISTORY_ENTRY int my_close(int fd)
{
    connections[connection_of(fd)].open = 0;
    return REAL(close)(fd);
}

HISTORY_ENTRY ssize_t my_read(int fd, void *to, size_t n)
{
    int from = connection_of(fd);
    ssize_t done = REAL(read)(fd, to, n);
    if (from && done > 0) connections[from].read += done;
    return done;
}

HISTORY_ENTRY ssize_t my_write(int fd, const void *bytes, size_t n)
{
    int to = connection_of(fd);
    if (to && to == fault.from &&
        make("deliver", memmem(bytes, n, fault.text, strlen(fault.text)) != 0)) {
        to = fault.to;
        fd = connections[to].fd;
    }
    ssize_t done = REAL(write)(fd, bytes, n);
    if (to && done > 0) connections[to].written += done;
    return done;
}

HISTORY_ENTRY int my_rename(const char *from, const char *to)
{
    int result = REAL(rename)(from, to);
    int here = result == 0 && fault.path[0] && strcmp(to, fault.path) == 0;
    if (make("lose", here)) unlink(to);
    if (make("save", here)) {
        unsigned char byte;
        int fd = open(to, O_RDWR);
        if (fd < 0 || pread(fd, &byte, 1, fault.offset) != 1) give_up("no such byte in the save");
        byte ^= 1;
        if (pwrite(fd, &byte, 1, fault.offset) != 1) give_up("the save cannot be changed");
        REAL(close)(fd);
    }
    return result;
}

#ifndef OBSERVED_GAME
INTERPOSE(my_select, select);
INTERPOSE(my_gettimeofday, gettimeofday);
INTERPOSE(my_time, time);
INTERPOSE(my_srandom, srandom);
INTERPOSE(my_srand, srand);
INTERPOSE(my_random, random);
INTERPOSE(my_rand, rand);
INTERPOSE(my_accept, accept);
INTERPOSE(my_gethostbyaddr, gethostbyaddr);
INTERPOSE(my_close, close);
INTERPOSE(my_read, read);
INTERPOSE(my_write, write);
INTERPOSE(my_rename, rename);
#endif
