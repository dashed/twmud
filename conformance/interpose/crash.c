/* Loaded into a server that can be replayed (runner/native/timetravel.c, so macOS only), both
 * when it is recorded and when it is replayed (interpose.h), to make it crash as a bug in the game would: SIGSEGV, which
 * the game handles by saving its players and aborting. A test chooses when.
 *
 * CRASH_DIR is a folder. At the start of each pulse, after the sleep and before the game reads
 * what its players typed, this looks there for:
 *   now      the test wants a crash: it is renamed to the number of this pulse, and the game
 *            crashes;
 *   NUMBER   a crash was asked for at this pulse: the game crashes again, as in the recording.
 *
 * The first change of mask in a new pulse is the game's sigsetmask(0) just after its
 * sleep. The recorder can keep some signals blocked there, or change the mask twice.
 * The pulse counter is advanced by the sleep, in both recording and replay. Check
 * exactly once at that boundary. Nothing here touches a descriptor of the game's. */

#include <dlfcn.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include "interpose.h"

static void crash_if_asked(void)
{
    const char *dir = getenv("CRASH_DIR");
    unsigned long (*tw_pulse)(void) = (unsigned long (*)(void))dlsym(RTLD_DEFAULT, "tw_pulse");
    if (!dir || !tw_pulse) return;
    static unsigned long last;
    unsigned long pulse = tw_pulse();
    if (pulse == last) return; /* including pulse zero, before the first sleep */
    last = pulse;
    char now[1024], at[1024];
    snprintf(now, sizeof now, "%s/now", dir);
    snprintf(at, sizeof at, "%s/%lu", dir, pulse);
    if (access(at, F_OK) == 0 || (access(now, F_OK) == 0 && rename(now, at) == 0))
        raise(SIGSEGV);
}

static int my_sigsetmask(int mask)
{
    int old = REAL(sigsetmask)(mask);
    crash_if_asked();
    return old;
}

INTERPOSE(my_sigsetmask, sigsetmask);
