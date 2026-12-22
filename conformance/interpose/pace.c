/* Loaded into the server with DYLD_INSERT_LIBRARIES to make its clock run fast.
 *
 * game_loop in src/main.c does one pulse of work and then sleeps in select, with no
 * descriptors, until a quarter of a second has passed. This sleeps for PACE_US microseconds
 * instead. Everything else runs unchanged. */

#include <stdlib.h>
#include <sys/select.h>
#include <time.h>

#define INTERPOSE(mine, theirs)                                                       \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {        \
        const void *a, *b;                                                            \
    } interpose_##theirs = {(const void *)mine, (const void *)theirs}

static int my_select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout)
{
    if (n == 0 && !r && !w && !e && timeout) {
        const char *pace = getenv("PACE_US");
        struct timespec moment = {0, (pace ? atol(pace) : 200) * 1000};
        nanosleep(&moment, 0);
        return 0;
    }
    return select(n, r, w, e, timeout);
}

INTERPOSE(my_select, select);
