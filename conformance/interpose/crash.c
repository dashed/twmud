/* Loaded into a server that can be replayed (runner/native/timetravel.c), both when it is
 * recorded and when it is replayed, to make it crash as a bug in the game would: SIGSEGV, which
 * the game handles by saving its players and aborting. A test chooses when.
 *
 * CRASH_DIR is a folder. At the start of each pulse, after the sleep and before the game reads
 * what its players typed, this looks there for:
 *   now      the test wants a crash: it is renamed to the number of this pulse, and the game
 *            crashes;
 *   NUMBER   a crash was asked for at this pulse: the game crashes again, as in the recording.
 *
 * The game calls sigsetmask(0) once in each pulse, just after its sleep, in a recording and in
 * a replay; `tw` passes the call on, and does not take it over as it does the sleep. Nothing
 * here touches a descriptor of the game's. */

#include <dlfcn.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define INTERPOSE(mine, theirs)                                                       \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {        \
        const void *a, *b;                                                            \
    } interpose_##theirs = {(const void *)mine, (const void *)theirs}

static void crash_if_asked(void)
{
    const char *dir = getenv("CRASH_DIR");
    unsigned long (*tw_pulse)(void) = (unsigned long (*)(void))dlsym(RTLD_DEFAULT, "tw_pulse");
    if (!dir || !tw_pulse) return;
    char now[1024], at[1024];
    snprintf(now, sizeof now, "%s/now", dir);
    snprintf(at, sizeof at, "%s/%lu", dir, tw_pulse());
    if (access(at, F_OK) == 0 || (access(now, F_OK) == 0 && rename(now, at) == 0))
        raise(SIGSEGV);
}

static int my_sigsetmask(int mask)
{
    int old = sigsetmask(mask);
    if (mask == 0) crash_if_asked();
    return old;
}

INTERPOSE(my_sigsetmask, sigsetmask);
