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

/* Each call lives in its own archive member. The linker takes just
 * the calls the driver leaves open, before searching the system library. */
#ifndef TW_DRIVER_MICROSECONDS
time_t time(time_t *out) __THROW
{
    if (out)
        *out = 1749999990;
    return 1749999990;
}

#else
#ifdef __GLIBC__
int gettimeofday(struct timeval *__restrict out, void *__restrict) __THROW
#else
int gettimeofday(struct timeval *out, void *)
#endif
{
    out->tv_sec = time(0);
    out->tv_usec = 0;
    return 0;
}
#endif
