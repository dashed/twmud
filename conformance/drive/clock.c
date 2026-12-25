/* The clock of every driver: drive.mk links this with each of them, so none reads that of the machine.
 * The server asks it for the date, for ages and for who was away how long, and begins its second
 * generator of random numbers with it (init_mm in xrand.c).
 *
 * It stands still, at NOW in conformance/src/world.rs. A driver that needs another time has a
 * time() of its own, which the second generator follows. One that has a gettimeofday() too begins
 * that generator with something else. */

#include <sys/time.h>
#include <time.h>

#ifndef __THROW
#define __THROW
#endif

__attribute__((weak)) time_t time(time_t *out) __THROW
{
    if (out)
        *out = 1749999990;
    return 1749999990;
}

#ifdef __GLIBC__
__attribute__((weak)) int gettimeofday(struct timeval *__restrict out, void *__restrict) __THROW
#else
__attribute__((weak)) int gettimeofday(struct timeval *out, void *)
#endif
{
    out->tv_sec = time(0);
    out->tv_usec = 0;
    return 0;
}
