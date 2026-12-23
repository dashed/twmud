/* Loaded into the server that `tw serve --record` runs, with DYLD_INSERT_LIBRARIES, to keep
 * what it sends to each player, and each pulse's fingerprint as the recording should have it.
 *
 * The library of `tw` sees each call first and then calls these. For each pulse, a recording
 * holds a hash of all that the game wrote to its players (each write's descriptor and bytes)
 * and of each random number it drew, unless there was neither (runner/native/timetravel.c).
 * This works out the same hash from the calls themselves. A replay writes nowhere: these
 * fingerprints are what it is compared with.
 *
 * SENT_LOG gets, in order, with numbers in little-endian:
 *   'W', connection (4 bytes), length (4 bytes), the bytes   each write to a connection
 *   'P', whether anything happened (1 byte), hash (8 bytes)  the end of each pulse
 * Connections count from 1, in the order they were accepted. Only the program named
 * SENT_PROGRAM writes there, if it is set. The file is opened for each entry, so that the
 * game's descriptors keep their numbers. */

#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <unistd.h>

#define INTERPOSE(mine, theirs)                                                       \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {        \
        const void *a, *b;                                                            \
    } interpose_##theirs = {(const void *)mine, (const void *)theirs}

enum { MAX_FDS = 256 };

static const uint64_t HASH_START = 14695981039346656037ULL;
static uint64_t pulse_hash = 14695981039346656037ULL;
static int pulse_did_something;
static unsigned connection[MAX_FDS];
static unsigned accepted;

static const char *log_path(void)
{
    static const char *path;
    static int known;
    if (!known) {
        const char *only = getenv("SENT_PROGRAM");
        path = (!only || strcmp(only, getprogname()) == 0) ? getenv("SENT_LOG") : NULL;
        known = 1;
    }
    return path;
}

static void put(const void *head, size_t head_length, const void *bytes, size_t length)
{
    int fd = open(log_path(), O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (fd < 0) return;
    const void *parts[2] = {head, bytes};
    size_t lengths[2] = {head_length, length};
    for (int i = 0; i < 2; i++) {
        const char *at = parts[i];
        size_t left = lengths[i];
        while (left > 0) {
            ssize_t done = write(fd, at, left);
            if (done <= 0) break;
            at += done;
            left -= (size_t)done;
        }
    }
    close(fd);
}

static void hash(const void *bytes, size_t n)
{
    pulse_did_something = 1;
    for (size_t i = 0; i < n; i++)
        pulse_hash = (pulse_hash ^ ((const unsigned char *)bytes)[i]) * 1099511628211ULL;
}

static int my_accept(int s, struct sockaddr *address, socklen_t *length)
{
    int fd = accept(s, address, length);
    if (fd >= 0 && fd < MAX_FDS) connection[fd] = ++accepted;
    return fd;
}

static ssize_t my_write(int fd, const void *from, size_t n)
{
    int ours = fd >= 0 && fd < MAX_FDS && connection[fd] && log_path();
    if (ours) {
        hash(&fd, sizeof fd);
        hash(from, n);
    }
    ssize_t done = write(fd, from, n);
    if (ours && done > 0) {
        unsigned char head[9] = {'W'};
        for (int i = 0; i < 4; i++) {
            head[1 + i] = (unsigned char)(connection[fd] >> (8 * i));
            head[5 + i] = (unsigned char)((uint32_t)done >> (8 * i));
        }
        put(head, sizeof head, from, (size_t)done);
    }
    return done;
}

static int my_close(int fd)
{
    if (fd >= 0 && fd < MAX_FDS) connection[fd] = 0;
    return close(fd);
}

/* The game sleeps at the end of each pulse in a select with no descriptors. */
static int my_select(int n, fd_set *in, fd_set *out, fd_set *ex, struct timeval *wait)
{
    if (n == 0 && log_path()) {
        unsigned char entry[10] = {'P', (unsigned char)pulse_did_something};
        for (int i = 0; i < 8; i++) entry[2 + i] = (unsigned char)(pulse_hash >> (8 * i));
        put(entry, sizeof entry, NULL, 0);
        pulse_hash = HASH_START;
        pulse_did_something = 0;
    }
    return select(n, in, out, ex, wait);
}

static long my_random(void)
{
    if (log_path()) hash("r", 1);
    return random();
}

static int my_rand(void)
{
    if (log_path()) hash("R", 1);
    return rand();
}

INTERPOSE(my_accept, accept);
INTERPOSE(my_write, write);
INTERPOSE(my_close, close);
INTERPOSE(my_select, select);
INTERPOSE(my_random, random);
INTERPOSE(my_rand, rand);
