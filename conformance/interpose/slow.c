/* Loaded into the server (interpose.h) to make one client look slow: a write to it takes
 * only part of the bytes, or none (EAGAIN), as when the client has not read what came before.
 *
 * SLOW_FILE names a file that holds the client's own port and a mode, and may change while
 * the server runs. No file, or another client: nothing is changed.
 *
 *   PORT some   each write takes all, a part or nothing, by chance (from SLOW_SEED)
 *   PORT cut    the next GMCP message is cut in its middle, and nothing goes after it */

#include <arpa/inet.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include "interpose.h"

static unsigned long long state;

static unsigned chance(unsigned n)
{
    if (!state) {
        const char *seed = getenv("SLOW_SEED");
        state = (seed ? strtoull(seed, 0, 10) : 1) * 2 + 1;
    }
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return (unsigned)((state >> 16) % n);
}

/* The mode for `fd`: 's', 'c', or 0 when it is not the slow client. */
static char mode(int fd)
{
    const char *name = getenv("SLOW_FILE");
    struct sockaddr_in peer;
    socklen_t size = sizeof peer;
    int port = 0;
    char word[8] = "";
    FILE *file;

    if (!name || getpeername(fd, (struct sockaddr *)&peer, &size) != 0 ||
        peer.sin_family != AF_INET || !(file = fopen(name, "r")))
        return 0;
    if (fscanf(file, "%d %7s", &port, word) != 2 || port != ntohs(peer.sin_port))
        word[0] = 0;
    fclose(file);
    return word[0];
}

static ssize_t my_write(int fd, const void *bytes, size_t n)
{
    static const unsigned char gmcp[] = {255, 250, 201};
    static int cut;
    int error = errno;
    char slow = mode(fd);

    errno = error;
    if (slow == 's') {
        unsigned kind = chance(3);
        if (kind == 0) {
            errno = EAGAIN;
            return -1;
        }
        if (kind == 1 && n > 1)
            n = 1 + chance((unsigned)n - 1);
    } else if (slow == 'c') {
        if (cut) {
            errno = EAGAIN;
            return -1;
        }
        if (n > sizeof gmcp && !memcmp(bytes, gmcp, sizeof gmcp)) {
            cut = 1;
            n /= 2;
        }
    }
    return REAL(write)(fd, bytes, n);
}

INTERPOSE(my_write, write);
