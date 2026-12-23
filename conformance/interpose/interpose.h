/* How the libraries in this directory replace a function of the C library in a program
 * that loads them first, and still call the original.
 *
 *   INTERPOSE(my_f, f)   the program, and the libraries it loads, call my_f for f
 *   REAL(f)              the original f: what my_f and the rest of the library call
 *
 * macOS (DYLD_INSERT_LIBRARIES): an entry in dyld's __interpose section. The library's own
 * calls are not redirected, so REAL(f) is f.
 *
 * Linux (LD_PRELOAD): the library defines f itself, as another name for my_f, and finds
 * the original with dlsym(RTLD_NEXT), the next definition after its own. Its own calls of f
 * would come back to it, so it calls REAL(f). Build with -U_FORTIFY_SOURCE, whose inline
 * versions of some of these functions would clash with ours. */

#ifndef INTERPOSE_H
#define INTERPOSE_H

#ifdef __APPLE__

#define INTERPOSE(mine, theirs)                                                             \
    __attribute__((used)) static struct { const void *m, *t; } interpose_##theirs           \
        __attribute__((section("__DATA,__interpose"))) = {(const void *)&mine, (const void *)&theirs}

#define REAL(f) f

#else

#include <dlfcn.h>
#include <stdlib.h>

#define INTERPOSE(mine, theirs)                                                             \
    __attribute__((used)) static const void *keep_##mine = (const void *)&mine;            \
    extern __typeof__(theirs) theirs __attribute__((alias(#mine), visibility("default")))

static inline void *interpose_next(const char *name)
{
    void *found = dlsym(RTLD_NEXT, name);
    if (!found) abort();
    return found;
}

/* Looked up once for each place that calls it. */
#define REAL(f)                                                                             \
    (*({                                                                                    \
        static __typeof__(&f) real_;                                                        \
        if (!real_) real_ = (__typeof__(&f))interpose_next(#f);                             \
        real_;                                                                              \
    }))

#endif

#endif
