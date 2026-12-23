/* Loaded into the server (interpose.h) to make its clock run fast.
 *
 * game_loop in src/main.c does one pulse of work and then sleeps in select, with no
 * descriptors, until a quarter of a second has passed. This sleeps for PACE_US microseconds
 * instead. With PACE_SEED, the game's random numbers start from that instead of the time.
 * Everything else runs unchanged. */

#include <stdlib.h>
#include <sys/select.h>
#include <time.h>

#include "interpose.h"

static int my_select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout)
{
    if (n == 0 && !r && !w && !e && timeout) {
        const char *pace = getenv("PACE_US");
        struct timespec moment = {0, (pace ? atol(pace) : 200) * 1000};
        nanosleep(&moment, 0);
        return 0;
    }
    return REAL(select)(n, r, w, e, timeout);
}

static void my_srandom(unsigned seed)
{
    const char *fixed = getenv("PACE_SEED");
    REAL(srandom)(fixed ? (unsigned)strtoul(fixed, 0, 10) : seed);
}

INTERPOSE(my_select, select);
INTERPOSE(my_srandom, srandom);
