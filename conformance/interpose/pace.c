/* Loaded into the server (interpose.h) to make its clock run fast.
 *
 * game_loop in src/main.c does one pulse of work and then sleeps in select, with no
 * descriptors, until a quarter of a second has passed. This sleeps for PACE_US microseconds
 * instead. With PACE_SEED, the game's random numbers start from that instead of the time.
 * With PACE_TIME, a Unix time, the server starts at that time, and from there the seconds
 * pass as they do. Everything else runs unchanged.
 *
 * When there is a file PACE_CRASH, the server crashes in its next sleep, as a bug in the game
 * would make it: SIGSEGV. Nothing is half done there, and no lock is held. */

#include <signal.h>
#include <stdlib.h>
#include <sys/select.h>
#include <time.h>
#include <unistd.h>

#include "interpose.h"

static int my_select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout)
{
    if (n == 0 && !r && !w && !e && timeout) {
        const char *pace = getenv("PACE_US");
        struct timespec moment = {0, (pace ? atol(pace) : 200) * 1000};
        const char *crash = getenv("PACE_CRASH");
        nanosleep(&moment, 0);
        if (crash && access(crash, F_OK) == 0) raise(SIGSEGV);
        return 0;
    }
    return REAL(select)(n, r, w, e, timeout);
}

static void my_srandom(unsigned seed)
{
    const char *fixed = getenv("PACE_SEED");
    REAL(srandom)(fixed ? (unsigned)strtoul(fixed, 0, 10) : seed);
}

static time_t my_time(time_t *out)
{
    static time_t first;
    const char *start = getenv("PACE_TIME");
    time_t now = REAL(time)(0);

    if (!first)
        first = now;
    if (start)
        now += atol(start) - first;
    if (out)
        *out = now;
    return now;
}

INTERPOSE(my_select, select);
INTERPOSE(my_srandom, srandom);
INTERPOSE(my_time, time);
