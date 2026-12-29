/* Loaded into `tw` (interpose.h) to make its clock run CLOCK_SPEED times as fast, so that
 * a test does not wait 30 seconds for a deadline. Rust's Instant reads CLOCK_UPTIME_RAW on
 * macOS and CLOCK_MONOTONIC on Linux, and thread::sleep calls nanosleep. The program itself
 * is unchanged.
 *
 * With CLOCK_NO_LOCK set, flock succeeds without locking: a `tw` that takes no lock.
 *
 * With CLOCK_DIE_AT_START set, `tw` is killed when the process it made is about to become the
 * server, so `tw` can do nothing after that. */

#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/file.h>
#include <time.h>
#include <unistd.h>

#include "interpose.h"

#ifdef __APPLE__
#define INSTANT CLOCK_UPTIME_RAW
#else
#define INSTANT CLOCK_MONOTONIC
#endif

static int64_t speed = 1;
static int no_lock;
static int die_at_start;
/* Looked up early: the new process should do little before it becomes the server. */
static int (*real_execvp)(const char *, char *const[]);
static int64_t start;

static int64_t nanos(struct timespec t)
{
    return t.tv_sec * 1000000000LL + t.tv_nsec;
}

static struct timespec spec(int64_t n)
{
    struct timespec t = {n / 1000000000LL, n % 1000000000LL};
    return t;
}

__attribute__((constructor)) static void set_up(void)
{
    const char *text = getenv("CLOCK_SPEED");
    struct timespec now;

    if (text && atoi(text) > 0)
        speed = atoi(text);
    no_lock = getenv("CLOCK_NO_LOCK") != 0;
    die_at_start = getenv("CLOCK_DIE_AT_START") != 0;
    real_execvp = &REAL(execvp);
    REAL(clock_gettime)(INSTANT, &now);
    start = nanos(now);
#ifdef __APPLE__
    /* This clock belongs to tw alone. A system helper can use a
     * different CPU subtype from the test binary that loaded it. */
    if (unsetenv("DYLD_INSERT_LIBRARIES") != 0)
        abort();
#endif
}

static int my_clock_gettime(clockid_t id, struct timespec *t)
{
    int result = REAL(clock_gettime)(id, t);
    if (result == 0 && id == INSTANT)
        *t = spec(start + (nanos(*t) - start) * speed);
    return result;
}

static int my_nanosleep(const struct timespec *wanted, struct timespec *left)
{
    struct timespec shorter = spec(nanos(*wanted) / speed);
    int result = REAL(nanosleep)(&shorter, left);
    if (result != 0 && left)
        *left = spec(nanos(*left) * speed);
    return result;
}

static int my_flock(int fd, int operation)
{
    return no_lock ? 0 : REAL(flock)(fd, operation);
}

/* `tw` starts a server with fork and execvp, and waits for the execvp. */
static int my_execvp(const char *file, char *const arguments[])
{
    if (die_at_start)
        kill(getppid(), SIGKILL);
    return real_execvp(file, arguments);
}

INTERPOSE(my_clock_gettime, clock_gettime);
INTERPOSE(my_nanosleep, nanosleep);
INTERPOSE(my_flock, flock);
INTERPOSE(my_execvp, execvp);
