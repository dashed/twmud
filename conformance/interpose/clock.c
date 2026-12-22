/* Loaded into `tw` with DYLD_INSERT_LIBRARIES to make its clock run CLOCK_SPEED times as
 * fast, so that a test does not wait 30 seconds for a deadline. Rust's Instant reads
 * CLOCK_UPTIME_RAW, and thread::sleep calls nanosleep. The program itself is unchanged.
 *
 * With CLOCK_NO_LOCK set, flock succeeds without locking: a `tw` that takes no lock. */

#include <stdint.h>
#include <stdlib.h>
#include <sys/file.h>
#include <time.h>

#define INTERPOSE(mine, theirs)                                                       \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {        \
        const void *a, *b;                                                            \
    } interpose_##theirs = {(const void *)mine, (const void *)theirs}

static int64_t speed = 1;
static int no_lock;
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
    clock_gettime(CLOCK_UPTIME_RAW, &now);
    start = nanos(now);
}

static int my_clock_gettime(clockid_t id, struct timespec *t)
{
    int result = clock_gettime(id, t);
    if (result == 0 && id == CLOCK_UPTIME_RAW)
        *t = spec(start + (nanos(*t) - start) * speed);
    return result;
}

static int my_nanosleep(const struct timespec *wanted, struct timespec *left)
{
    struct timespec shorter = spec(nanos(*wanted) / speed);
    int result = nanosleep(&shorter, left);
    if (result != 0 && left)
        *left = spec(nanos(*left) * speed);
    return result;
}

static int my_flock(int fd, int operation)
{
    return no_lock ? 0 : flock(fd, operation);
}

INTERPOSE(my_clock_gettime, clock_gettime);
INTERPOSE(my_nanosleep, nanosleep);
INTERPOSE(my_flock, flock);
