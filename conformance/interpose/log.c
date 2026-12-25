/* Loaded into the server (interpose.h), so that a signal can come while it writes a line of its
 * log. Linux only: this is about glibc.
 *
 * slog asks localtime for the time. That takes a lock, and then reads the file that TZ names. As
 * soon as there is a file LOG_ZONE, TZ names that one. A named pipe holds localtime there, with
 * the lock, and whoever can open the pipe to write knows that the server has come to it.
 *
 * Just before that comes one SIGVTALRM, as after 15 minutes of work. At the next one, the server
 * sees that it has not done a pulse since. */

#include <signal.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

#include "interpose.h"

static struct tm *my_localtime(const time_t *t)
{
    static int is_there;
    const char *zone = getenv("LOG_ZONE");
    if (!is_there && zone && access(zone, F_OK) == 0) {
        is_there = 1;
        raise(SIGVTALRM);
        setenv("TZ", zone, 1);
    }
    return REAL(localtime)(t);
}

INTERPOSE(my_localtime, localtime);
