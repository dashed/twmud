/*
 * timetravel.c - freeze, rewind, record and replay the game server.
 *
 * `tw` links this library into the server it builds. It interposes a few system calls and does
 * nothing at all unless `tw` sets one of these:
 *
 *   TW_TIMELINE=FD   take orders from `tw` on this socket: copy, freeze, run
 *   TW_RECORD=FILE   write down everything that reaches the game from outside
 *   TW_REPLAY=FILE   feed the game a recording, with no players and no waiting
 *   TW_REPLAYED=FILE while replaying, keep in this file how far the replay got
 *   TW_STOP_AT=N     while replaying, stop for a debugger before pulse N
 *   TW_WATCH=FD      while replaying, send what the game sends to its players to this socket
 *
 * Timeline. A copy of the server is a fork with its own copy of lib/, both made at the top of the
 * game loop, where no command is half done. It waits on a private socket to `tw` and touches
 * nothing. The process whose files are at lib/ is the live server, and each one checks that before
 * it runs; `tw` rewinds by swapping two directories, which is atomic. spec/timetravel.spock has the
 * design and the reasons.
 *
 * Record and replay. Apart from its files, the server learns about the world only from the calls
 * below: the clock, select, accept, read and a few others. A recording holds their results in order.
 * The random generators start from the clock, so they follow. While recording, the clock stands
 * still during a pulse, so one reading per pulse is enough. The game also reads memory that it never
 * set, so while recording or replaying it gets zeros there instead of whatever was left behind.
 *
 * NOT recorded: what programs started by the server print, and ident lookups. A replay that
 * differs from the recording says so and ends: each pulse, what the game sent to its players and how
 * often it drew a random number must be the same. That holds for the last pulse too, when the game
 * ends with exit() or abort(), as it does after a crash. A recording whose server was killed by a
 * signal stops without it, and its replay ends there.
 *
 * A recording contains all that players typed, passwords too.
 */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <netdb.h>
#include <malloc/malloc.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/clonefile.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/*
 * Bugs on purpose, for conformance/tests/suite/timeline.rs, which must catch each one at the step
 * where it goes wrong. Only a build with -DTW_BREAK=N has bug N; `tw` builds the library without.
 *
 *   1  a copy takes the live server's files for its own
 *   2  a server that is told to freeze says it has, and goes on
 *   3  a server that wakes stays in the directory where it froze, which is not lib/ any more
 */
#ifndef TW_BREAK
#define TW_BREAK 0
#endif

enum {
    /* The game never sees a descriptor this high: it stops at 127 players. */
    OWN_FDS = 200,
    MAX_FDS = 256,
    MAX_COPIES = 256,
    MAX_OPEN = 64
};

static int control = -1; /* to `tw`; only the live server reads or writes it */
static int recorder = -1;
static int watch = -1; /* to `tw replay --watch` */
static const unsigned char *replay, *replay_end, *replay_start;
/* For `tw`, which reads it after the replay ends: how many bytes of the recording the replay has
 * used, and its pulse. Still 0 if it never began. */
static volatile uint64_t *replayed;

static int64_t behind; /* how far the game's clock is behind the real one, in microseconds */
static int64_t steady; /* the clock while recording or replaying */
static unsigned long pulses, stop_at;

/* Which connection a descriptor is: 1 for the first one accepted, 0 for anything else. */
static unsigned connection[MAX_FDS];
static unsigned accepted;

static int64_t real_now(void)
{
    struct timeval t;
    gettimeofday(&t, NULL);
    return t.tv_sec * 1000000LL + t.tv_usec;
}

static int is_steady(void) { return recorder >= 0 || replay != NULL; }

static int64_t game_now(void) { return is_steady() ? steady : real_now() - behind; }

static int is_connection(int fd) { return fd >= 0 && fd < MAX_FDS && connection[fd] != 0; }

static void complain(const char *format, ...)
{
    char text[PATH_MAX + 256];
    va_list args;
    va_start(args, format);
    vsnprintf(text, sizeof text, format, args);
    va_end(args);
    fprintf(stderr, "timetravel: %s\n", text);
}

/* One line to `tw`, with a descriptor if `pass` is not -1. */
static int tell(int to, int pass, const char *format, ...)
{
    char text[PATH_MAX + 128];
    va_list args;
    va_start(args, format);
    int n = vsnprintf(text, sizeof text, format, args);
    va_end(args);

    struct iovec part = {text, (size_t)n};
    char space[CMSG_SPACE(sizeof(int))] = {0};
    struct msghdr m = {0};
    m.msg_iov = &part;
    m.msg_iovlen = 1;
    if (pass >= 0) {
        m.msg_control = space;
        m.msg_controllen = sizeof space;
        struct cmsghdr *h = CMSG_FIRSTHDR(&m);
        h->cmsg_level = SOL_SOCKET;
        h->cmsg_type = SCM_RIGHTS;
        h->cmsg_len = CMSG_LEN(sizeof(int));
        memcpy(CMSG_DATA(h), &pass, sizeof pass);
    }
    return sendmsg(to, &m, 0) == n ? 0 : -1;
}

/* ---- Recording ------------------------------------------------------------------------------ */

/*
 * A file is a header and then entries, each a letter and its data. Numbers are LEB128.
 *
 *   header: "TWREC2\n", clock at the start, name and length of the file it continues (or "" and 0)
 *   p              select: nothing to read, everything writable
 *   P ret in out ex   select, with the descriptors readable, NOT writable, and with exceptions
 *   T us           the pulse's sleep is over, and the clock has moved on by `us`
 *   S n            signal n arrived during that sleep
 *   A on fd addr   accept on descriptor `on` gave fd, with the 16-byte address
 *   R fd n bytes   read n bytes from a connection; n = 0 is the end
 *   W k fd n       a write to a connection wrote n bytes, not all it was given
 *   X k fd n       a write to a connection failed with errno n
 *   N fd addr      getpeername
 *   G name         gethostbyaddr, "" for not found
 *   E fd n         the call on fd failed with errno n (instead of P, A, R or N; select: its first
 *                  argument)
 *   H hash         the pulse that ends here sent this to players and drew this many random numbers;
 *                  the last entry when the game ends with exit() or abort(), even after a pulse
 *                  that did neither
 *
 * A write that writes everything has no entry, so W and X say which write they are: the one after
 * k writes that had none, since the entry before.
 *
 * "TWREC1" recordings, from before W and X said which write they were, and before A, N and E named
 * their descriptor, are replayed by the library that made them, which is copied beside them.
 */
static const char MAGIC[] = "TWREC2\n";
static char record_path[PATH_MAX];
static uint64_t record_length;

static unsigned char pending[1 << 17];
static size_t pending_length;

static const uint64_t HASH_START = 14695981039346656037ULL;
static uint64_t pulse_hash;
static int pulse_did_something;

/* Entries so far, and writes to connections since `entries` was `written_after`. */
static uint64_t entries, written_after, writes_since;

static void hash(const void *bytes, size_t n)
{
    pulse_did_something = 1;
    for (size_t i = 0; i < n; i++)
        pulse_hash = (pulse_hash ^ ((const unsigned char *)bytes)[i]) * 1099511628211ULL;
}

static void flush_record(void)
{
    if (recorder < 0 || pending_length == 0) return;
    size_t done = 0;
    while (done < pending_length) {
        ssize_t n = write(recorder, pending + done, pending_length - done);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) {
            complain("recording stopped: %s", strerror(errno));
            close(recorder);
            recorder = -1;
            behind = real_now() - steady;
            return;
        }
        done += (size_t)n;
    }
    record_length += pending_length;
    pending_length = 0;
}

static void put_bytes(const void *bytes, size_t n)
{
    if (pending_length + n > sizeof pending) flush_record();
    if (n > sizeof pending) return; /* never: the game reads at most 32 KiB at a time */
    memcpy(pending + pending_length, bytes, n);
    pending_length += n;
}

static void put(uint64_t n)
{
    unsigned char bytes[10];
    size_t length = 0;
    do {
        bytes[length++] = (unsigned char)((n & 0x7f) | (n > 0x7f ? 0x80 : 0));
        n >>= 7;
    } while (n);
    put_bytes(bytes, length);
}

static void put_tag(char tag)
{
    entries++;
    put_bytes(&tag, 1);
}

static void put_error(int fd, int error)
{
    put_tag('E');
    put((uint64_t)fd);
    put((uint64_t)error);
}

/* How many writes to connections had no entry since the last entry, this one not counted. */
static uint64_t quiet_writes(void)
{
    if (written_after != entries) {
        written_after = entries;
        writes_since = 0;
    }
    return writes_since++;
}

/* Start a recording file. It continues `parent`, up to `length`, unless `parent` is empty. */
static int open_record(const char *path, const char *parent, uint64_t length)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL | O_APPEND | O_CLOEXEC, 0600);
    if (fd < 0) return -1;
    /* The game lowers this limit, and a descriptor above it cannot be made any more. */
    struct rlimit games, enough = {2 * MAX_FDS, 2 * MAX_FDS};
    getrlimit(RLIMIT_NOFILE, &games);
    enough.rlim_max = games.rlim_max;
    setrlimit(RLIMIT_NOFILE, &enough);
    int high = recorder >= 0 ? dup2(fd, recorder) : fcntl(fd, F_DUPFD, OWN_FDS);
    setrlimit(RLIMIT_NOFILE, &games);
    close(fd);
    if (high < 0) return -1;
    fcntl(high, F_SETFD, FD_CLOEXEC);
    recorder = high;
    snprintf(record_path, sizeof record_path, "%s", path);
    record_length = 0;
    pending_length = 0;
    put_bytes(MAGIC, sizeof MAGIC - 1);
    put((uint64_t)steady);
    put(strlen(parent));
    put_bytes(parent, strlen(parent));
    put(length);
    flush_record();
    return recorder < 0 ? -1 : 0;
}

/* ---- Replaying ------------------------------------------------------------------------------ */

static void replay_ends(const char *how, const char *detail)
{
    fflush(NULL);
    complain("%s at pulse %lu%s%s", how, pulses, *detail ? ": " : "", detail);
    if (control >= 0) tell(control, -1, "%s %lu %s\n", how, pulses, detail);
    _exit(strcmp(how, "end") == 0 ? 0 : 71);
}

static void diverged(const char *detail) { replay_ends("diverged", detail); }

/* Every step through the recording goes here. */
static void skip(size_t n)
{
    replay += n;
    if (replayed) replayed[0] = (uint64_t)(replay - replay_start);
}

static uint64_t get(void)
{
    uint64_t n = 0;
    for (int shift = 0; replay < replay_end && shift < 64; shift += 7) {
        unsigned char byte = *replay;
        skip(1);
        n |= (uint64_t)(byte & 0x7f) << shift;
        if (!(byte & 0x80)) return n;
    }
    replay_ends("end", "");
    return 0;
}

static void get_bytes(void *to, size_t n)
{
    if ((size_t)(replay_end - replay) < n) replay_ends("end", "");
    memcpy(to, replay, n);
    skip(n);
}

static int next_is(char tag) { return replay < replay_end && *replay == (unsigned char)tag; }

/* The next entry must be `tag`, for a call on `fd` (-1 for none). Returns -1, with errno set, if
 * the call had failed instead. */
static int take(char tag, const char *call, int fd)
{
    if (replay >= replay_end) replay_ends("end", "");
    char got = (char)*replay;
    skip(1);
    if (got == tag) return 0;
    if (got == 'E') {
        if (get() != (uint64_t)fd) diverged("a call failed on another descriptor");
        errno = (int)get();
        return -1;
    }
    char detail[128];
    snprintf(detail, sizeof detail, "the game called %s, and the recording has '%c' next", call, got);
    diverged(detail);
    return -1;
}

/* The fingerprint of the pulse that ends now must be the recording's. */
static void check_pulse(void)
{
    if (!pulse_did_something && !next_is('H')) return;
    if (!next_is('H')) diverged("the game did something else than in the recording");
    skip(1);
    if (get() != pulse_hash) diverged("the game did something else than in the recording");
}

/* ---- Watching a replay ---------------------------------------------------------------------- */

/*
 * For `tw replay --watch`, a replay sends `tw` what the game sends to its players, and nothing that
 * they typed. A record is a letter, a 64-bit number and a 32-bit length, in this machine's byte
 * order, and then that many bytes:
 *
 *   H 1            this library can be watched; the first record
 *   O n            connection n opens: 1 is the first that the game took
 *   W n bytes      the game sent these to connection n
 *   C n            connection n closes
 *   T n clock      pulse n begins, at this clock (8 bytes, microseconds)
 *
 * The socket blocks, so `tw` sets the pace. If `tw` goes away, the replay goes on unwatched.
 */
static int send_all(int fd, const void *bytes, size_t n)
{
    const unsigned char *at = bytes;
    while (n > 0) {
        ssize_t sent = write(fd, at, n);
        if (sent < 0 && errno == EINTR) continue;
        if (sent <= 0) return -1;
        at += sent;
        n -= (size_t)sent;
    }
    return 0;
}

static void show(char tag, uint64_t number, const void *bytes, uint32_t n)
{
    if (watch < 0) return;
    int error = errno; /* the game may look at it after the call that this reports */
    unsigned char head[13];
    head[0] = (unsigned char)tag;
    memcpy(head + 1, &number, sizeof number);
    memcpy(head + 9, &n, sizeof n);
    if (send_all(watch, head, sizeof head) < 0 || send_all(watch, bytes, n) < 0) {
        close(watch);
        watch = -1;
    }
    errno = error;
}

/* ---- Freezing ------------------------------------------------------------------------------- */

struct open_file {
    int fd, flags, close_on_exec;
    off_t at;
    char path[PATH_MAX];
};

/* What a frozen server needs, beside its memory, to go on where it was. */
struct moment {
    int64_t since;
    struct itimerval cpu_timer;
    int count;
    struct open_file files[MAX_OPEN];
};

static struct moment moment;
static char lib[PATH_MAX];
static struct stat own; /* the directory with this server's own files, wherever it is now */
static pid_t copies[MAX_COPIES];
static int copy_count;

/*
 * Note every open file under lib/. After a fork, both processes move the same file position, and
 * after a swap an open file still belongs to the other directory, so a server that wakes up opens
 * its files again.
 */
static const char *note_moment(void)
{
    static char problem[PATH_MAX + 64];
    size_t prefix = strlen(lib);
    moment.since = real_now();
    getitimer(ITIMER_VIRTUAL, &moment.cpu_timer);
    moment.count = 0;
    for (int fd = 0; fd < MAX_FDS; fd++) {
        struct stat open_one, named;
        struct open_file *f = &moment.files[moment.count];
        if (fstat(fd, &open_one) < 0 || !S_ISREG(open_one.st_mode)) continue;
        if (fcntl(fd, F_GETPATH, f->path) < 0) continue;
        if (strncmp(f->path, lib, prefix) != 0 || f->path[prefix] != '/') continue;
        if (stat(f->path, &named) < 0 || named.st_ino != open_one.st_ino) {
            snprintf(problem, sizeof problem, "%s is open but was deleted", f->path);
            return problem;
        }
        if (moment.count == MAX_OPEN - 1) return "too many open files";
        f->fd = fd;
        f->flags = fcntl(fd, F_GETFL) & (O_ACCMODE | O_APPEND | O_NONBLOCK);
        f->close_on_exec = fcntl(fd, F_GETFD);
        f->at = lseek(fd, 0, SEEK_CUR);
        moment.count++;
    }
    return NULL;
}

static int owns_lib(void)
{
    struct stat now;
    return stat(lib, &now) == 0 && now.st_ino == own.st_ino && now.st_dev == own.st_dev;
}

/* Only the synthetic timeline library limits a notice. A complete prefix alone
 * would convince a reader looking for the start of the greeting. */
static ssize_t notice_part(int fd, const char *part, size_t n)
{
#ifdef TW_SHORT_NOTICE
    static int again[MAX_FDS];
    if (again[fd]) {
        again[fd] = 0;
        errno = EINTR;
        return -1;
    }
    if (n > 27) {
        n = 27;
        again[fd] = 1;
    }
#endif
    return send(fd, part, n, MSG_DONTWAIT);
}

/* A line for the players of this server that were not there after `since`, or only for those. */
static void announce(const char *text, unsigned since, int newer)
{
    int saved = errno;
    char line[512];
    int n = snprintf(line, sizeof line, "\r\n*** %s ***\r\n", text);
    if (n > 0) {
        size_t length = (size_t)n < sizeof line ? (size_t)n : sizeof line - 1;
        for (int fd = 0; fd < MAX_FDS; fd++) {
            if (!connection[fd] || (connection[fd] > since) != newer) continue;
            /* No player can delay a swap or a stop. A short send advances
             * the line. Never spin on an interruption or a full socket. */
            size_t sent = 0;
            unsigned interrupted = 0;
            while (sent < length) {
                ssize_t part = notice_part(fd, line + sent, length - sent);
                if (part < 0 && errno == EINTR && interrupted++ < 4) continue;
                if (part <= 0) break;
                sent += (size_t)part;
            }
        }
    }
    errno = saved;
}

/* Returns what went wrong, or NULL: this process is now the live server. */
static const char *come_back(void)
{
    static char problem[PATH_MAX + 64];
    if (TW_BREAK != 3 && chdir(lib) < 0) return "cannot enter lib/";
    for (int i = 0; i < moment.count; i++) {
        struct open_file *f = &moment.files[i];
        int fd = open(f->path, f->flags);
        if (fd < 0 || (fd != f->fd && dup2(fd, f->fd) < 0) || lseek(f->fd, f->at, SEEK_SET) < 0) {
            snprintf(problem, sizeof problem, "cannot open %s again: %s", f->path, strerror(errno));
            return problem;
        }
        fcntl(f->fd, F_SETFD, f->close_on_exec);
        if (fd != f->fd) close(fd);
    }
    /* A forked process starts without timers, and this one is the game's guard against hanging. */
    if (moment.cpu_timer.it_interval.tv_sec) setitimer(ITIMER_VIRTUAL, &moment.cpu_timer, NULL);
    /* The game's clock goes on from where it stopped, so the game does not hurry to catch up. */
    behind += real_now() - moment.since;
    return NULL;
}

static volatile sig_atomic_t told_to_stop;

static void note_signal(int signal)
{
    if (signal == SIGHUP || signal == SIGINT || signal == SIGTERM) told_to_stop = signal;
}

/*
 * Do nothing until `tw` says "run" or is gone. Returns only in the live server.
 *
 * A signal to stop does nothing now, but it counts if the game goes on where it was: `tw` may have
 * sent it before it knew that this server froze. After a rewind (TEXT is given) it does not count.
 *
 * "run FILE TEXT": record to FILE from now on ("-" to leave that as it is), and tell the players.
 */
static void stay_frozen(int wake)
{
    static const int handled[] = {SIGHUP, SIGINT, SIGTERM, SIGALRM, SIGUSR2, SIGCHLD};
    enum { HANDLED = sizeof handled / sizeof *handled };
    struct sigaction note = {0}, old[HANDLED];
    char order[PATH_MAX + 512];

    told_to_stop = 0;
    note.sa_handler = note_signal;
    for (int i = 0; i < HANDLED; i++) sigaction(handled[i], &note, &old[i]);

    ssize_t n;
    for (;;) {
        n = read(wake, order, sizeof order - 1);
        if (n < 0 && errno == EINTR) continue;
        /* A one-byte order to retire after the live game has stopped.
         * EOF alone still means to recover if this is the current copy. */
        if (n > 0 && order[0] == '!') {
            if (TW_BREAK == 1) {
                int mark = open(".tw-retired", O_CREAT | O_WRONLY, 0600);
                if (mark < 0) _exit(70);
                close(mark);
            }
            _exit(0);
        }
        if (owns_lib()) break;
        if (n <= 0) _exit(0);
        tell(wake, -1, "no lib/ is not mine\n");
    }
    order[n > 0 ? n : 0] = '\0';
    order[strcspn(order, "\n")] = '\0';

    const char *problem = come_back();
    char *file = n > 0 ? strchr(order, ' ') : NULL;
    char *text = file ? strchr(++file, ' ') : NULL;
    if (text) *text++ = '\0';
    if (!problem && file && strcmp(file, "-") != 0 && recorder >= 0) {
        char parent[PATH_MAX];
        snprintf(parent, sizeof parent, "%s", record_path);
        if (open_record(file, parent, record_length) < 0) problem = "cannot start a new recording";
    }
    if (problem) {
        complain("%s", problem);
        tell(wake, -1, "no %s\n", problem);
        _exit(70);
    }
    for (int i = 0; i < HANDLED; i++) {
        /* The game blocks signals in its loop, so one may still wait. To ignore it drops it. */
        int stops = handled[i] == SIGHUP || handled[i] == SIGINT || handled[i] == SIGTERM;
        if (text || !stops) signal(handled[i], SIG_IGN);
        sigaction(handled[i], &old[i], NULL);
    }
    tell(wake, -1, "running\n");
    close(wake);
    if (text)
        announce(text, 0, 1);
    else if (told_to_stop)
        raise(told_to_stop);
}

/*
 * The end of a copy's socket that was sent to `tw`, until `tw` says "got". macOS shuts down a
 * socket that is on its way between two processes when the sender closes it too early: a look for
 * unreachable sockets, which any closing socket starts, takes it for one.
 */
static int on_its_way = -1;

static void arrived(void)
{
    if (on_its_way >= 0) close(on_its_way);
    on_its_way = -1;
}

/* "copy DIR": make DIR a copy of lib/ and fork a frozen copy of this server that owns it. */
static void make_copy(const char *dir)
{
    int64_t started = real_now();
    int ends[2];
    struct stat theirs;

    if (copy_count == MAX_COPIES) {
        tell(control, -1, "failed too many copies\n");
        return;
    }
    fflush(NULL);
    flush_record();
    const char *problem = note_moment();
    if (problem) {
        tell(control, -1, "failed %s\n", problem);
        return;
    }
    if (clonefile(lib, dir, 0) < 0 || stat(TW_BREAK == 1 ? lib : dir, &theirs) < 0) {
        tell(control, -1, "failed copying lib/: %s\n", strerror(errno));
        return;
    }
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, ends) < 0) {
        tell(control, -1, "failed socketpair: %s\n", strerror(errno));
        return;
    }
#ifdef TW_LAST_COPY
    int unreported = access(".tw-no-pid", F_OK) == 0;
#endif
    pid_t pid = fork();
    if (pid == 0) {
        close(ends[0]);
        arrived();
        own = theirs;
        copy_count = 0;
#ifdef TW_LAST_COPY
        /* The test releases us only when tw has seen the group still
         * present. Then take the ordinary EOF exit in stay_frozen. */
        if (unreported) {
            for (unsigned i = 0; unlink(".tw-free") != 0; i++) {
                if (i == 2000) _exit(70);
                usleep(5000);
            }
        }
#endif
        stay_frozen(ends[1]);
        return;
    }
    close(ends[1]);
    if (pid < 0) {
        tell(control, -1, "failed fork: %s\n", strerror(errno));
        close(ends[0]);
    } else {
        copies[copy_count++] = pid;
#ifdef TW_LAST_COPY
        /* The game blocks TERM over this poll. Test only: let the controller
         * stop after the fork but before it receives the copy's pid. */
        if (unreported && rename(".tw-no-pid", ".tw-held") != 0) _exit(70);
        if (unreported || unlink(".tw-last-copy") == 0) {
            for (unsigned i = 0;; i++) {
                sigset_t pending;
                if (sigpending(&pending) == 0 && sigismember(&pending, SIGTERM) == 1) break;
                if (i == 2000) _exit(70);
                usleep(5000);
            }
            if (unreported) {
                /* Process TERM and save normally. Exit closes the socket
                 * without ever having told tw about this copy. */
                on_its_way = ends[0];
                return;
            }
        }
#endif
        tell(control, ends[0], "copied %d %llu %u %lld\n", (int)pid,
             (unsigned long long)theirs.st_ino, accepted, (long long)(real_now() - started));
        on_its_way = ends[0];
    }
}

/* "freeze N TEXT": freeze this server, and tell the players who came after connection N. */
static void freeze(char *order)
{
    int ends[2];
    char *text = order;
    unsigned since = (unsigned)strtoul(order, &text, 10);

    fflush(NULL);
    flush_record();
    const char *problem = note_moment();
    if (!problem && socketpair(AF_UNIX, SOCK_STREAM, 0, ends) < 0) problem = "socketpair";
    if (problem) {
        tell(control, -1, "failed %s\n", problem);
        return;
    }
    if (*text == ' ') announce(text + 1, since, 1);
    tell(control, ends[0], "frozen %d %llu %u %lld\n", (int)getpid(),
         (unsigned long long)own.st_ino, accepted, 0LL);
    /* `tw` answers "got" at once. If it is gone, this end must close too, or nobody wakes up. */
    char got[8];
    while (recv(control, got, sizeof got, 0) < 0 && errno == EINTR) {}
    close(ends[0]);
    if (TW_BREAK == 2) return;
    stay_frozen(ends[1]);
}

/* Before anything else in a pulse: no command is half done, and no output waits. */
static void top_of_loop(void)
{
    static char order[PATH_MAX + 512];
    static size_t have;

    if (!lib[0]) {
        if (!getcwd(lib, sizeof lib) || stat(lib, &own) < 0) {
            complain("no rewinding: cannot find lib/: %s", strerror(errno));
            close(control);
            control = -1;
            return;
        }
        tell(control, -1, "ready %d %llu\n", (int)getpid(), (unsigned long long)own.st_ino);
    }
    for (int i = 0; i < copy_count; i++)
        if (waitpid(copies[i], NULL, WNOHANG) != 0) copies[i--] = copies[--copy_count];

    ssize_t n = recv(control, order + have, sizeof order - 1 - have, MSG_DONTWAIT);
    if (n == 0) { /* `tw` is gone, and the game goes on without it */
        arrived();
        close(control);
        control = -1;
        return;
    }
    if (n < 0) return;
    have += (size_t)n;
    order[have] = '\0';
    for (char *end; (end = strchr(order, '\n'));) {
        char line[sizeof order];
        *end = '\0';
        memcpy(line, order, (size_t)(end + 1 - order));
        have -= (size_t)(end + 1 - order);
        memmove(order, end + 1, have + 1);
        if (strcmp(line, "got") == 0)
            arrived();
        else if (strncmp(line, "copy ", 5) == 0)
            make_copy(line + 5);
        else if (strncmp(line, "freeze ", 7) == 0)
            freeze(line + 7);
        else
            tell(control, -1, "failed unknown order\n");
    }
}

/* How many pulses the game has begun: what `tw replay --at` takes. For other libraries. */
unsigned long tw_pulse(void) { return pulses; }

/* ---- The calls ------------------------------------------------------------------------------ */

static int tt_gettimeofday(struct timeval *t, void *zone)
{
    int result = gettimeofday(t, zone);
    if (t) {
        int64_t now = game_now();
        t->tv_sec = now / 1000000;
        t->tv_usec = (suseconds_t)(now % 1000000);
    }
    return result;
}

static time_t tt_time(time_t *t)
{
    time_t now = (time_t)(game_now() / 1000000);
    if (t) *t = now;
    return now;
}

/* Descriptors below `n` that are in `set` (or, if `not_in`, in `asked` and not in `set`). */
static int list_fds(int n, const fd_set *asked, const fd_set *set, int not_in, unsigned char *list)
{
    int count = 0;
    for (int fd = 0; set && fd < n && fd < MAX_FDS; fd++)
        if (not_in ? FD_ISSET(fd, asked) && !FD_ISSET(fd, set) : FD_ISSET(fd, set))
            list[count++] = (unsigned char)fd;
    return count;
}

static int recorded_poll(int n, fd_set *in, fd_set *out, fd_set *ex, struct timeval *wait)
{
    unsigned char ready[MAX_FDS], full[MAX_FDS], odd[MAX_FDS];
    fd_set asked;
    if (out) asked = *out;
    int result = select(n, in, out, ex, wait);
    if (result < 0) {
        int error = errno;
        put_error(n, error);
        errno = error;
        return result;
    }
    int r = list_fds(n, NULL, in, 0, ready), f = list_fds(n, &asked, out, 1, full),
        o = list_fds(n, NULL, ex, 0, odd);
    if (r + f + o == 0) {
        put_tag('p');
        return result;
    }
    put_tag('P');
    put((uint64_t)r);
    put_bytes(ready, (size_t)r);
    put((uint64_t)f);
    put_bytes(full, (size_t)f);
    put((uint64_t)o);
    put_bytes(odd, (size_t)o);
    return result;
}

static int count_fds(int n, const fd_set *set)
{
    unsigned char list[MAX_FDS];
    return list_fds(n, NULL, set, 0, list);
}

static int replayed_poll(int n, fd_set *in, fd_set *out, fd_set *ex)
{
    unsigned char list[MAX_FDS];
    if (next_is('p')) {
        skip(1);
        if (in) FD_ZERO(in);
        if (ex) FD_ZERO(ex);
        return count_fds(n, out);
    }
    if (take('P', "select", n) < 0) return -1;
    if (in) FD_ZERO(in);
    if (ex) FD_ZERO(ex);
    size_t r = get() % MAX_FDS;
    get_bytes(list, r);
    for (size_t i = 0; in && i < r; i++) FD_SET(list[i], in);
    size_t f = get() % MAX_FDS;
    get_bytes(list, f);
    for (size_t i = 0; out && i < f; i++) FD_CLR(list[i], out);
    size_t o = get() % MAX_FDS;
    get_bytes(list, o);
    for (size_t i = 0; ex && i < o; i++) FD_SET(list[i], ex);
    return count_fds(n, in) + count_fds(n, out) + count_fds(n, ex);
}

static const int stop_signals[] = {SIGHUP, SIGINT, SIGTERM, SIGUSR2, SIGALRM};
enum { STOP_SIGNALS = sizeof stop_signals / sizeof *stop_signals };
static int recorded_stops; /* the S entries of the sleep just ending */

static void next_pulse(void)
{
    pulses++;
    pulse_hash = HASH_START;
    pulse_did_something = 0;
    if (replayed) replayed[1] = pulses;
}

/* The sleep that ends a pulse. */
static int recorded_sleep(struct timeval *wait)
{
    if (pulse_did_something) {
        put_tag('H');
        put(pulse_hash);
    }
    int result = select(0, NULL, NULL, NULL, wait);
    int64_t now = real_now() - behind;
    put_tag('T');
    put((uint64_t)(now > steady ? now - steady : 0));
    if (now > steady) steady = now;
    sigset_t arrived;
    recorded_stops = 0;
    if (sigpending(&arrived) == 0)
        for (int i = 0; i < STOP_SIGNALS; i++)
            if (sigismember(&arrived, stop_signals[i])) {
                put_tag('S');
                put((uint64_t)stop_signals[i]);
                recorded_stops |= sigmask(stop_signals[i]);
            }
    next_pulse();
    flush_record();
    return result;
}

static int replayed_sleep(void)
{
    check_pulse();
    take('T', "select to sleep", -1);
    steady += (int64_t)get();
    while (next_is('S')) {
        skip(1);
        raise((int)get()); /* blocked until the game unblocks its signals, as it was then */
    }
    next_pulse();
    show('T', pulses, &steady, sizeof steady);
    return 0;
}

static int tt_select(int n, fd_set *in, fd_set *out, fd_set *ex, struct timeval *wait)
{
    if (n == 0) {
        if (replay) return replayed_sleep();
        if (recorder >= 0) return recorded_sleep(wait);
        return select(n, in, out, ex, wait);
    }
    /* The game polls all its players once per pulse, first thing, with no wait. */
    if (wait && wait->tv_sec == 0 && wait->tv_usec == 0) {
        /* Next come the sleep, which begins the next pulse, and then the players' commands. */
        if (replay && stop_at && pulses + 1 >= stop_at) {
            stop_at = 0;
            fflush(NULL);
            if (control >= 0) tell(control, -1, "stopped %lu\n", pulses + 1);
            raise(SIGSTOP);
        }
        if (!replay && control >= 0) top_of_loop();
    }
    if (replay) return replayed_poll(n, in, out, ex);
    if (recorder >= 0) return recorded_poll(n, in, out, ex, wait);
    return select(n, in, out, ex, wait);
}

static int tt_accept(int s, struct sockaddr *address, socklen_t *length)
{
    unsigned char bytes[sizeof(struct sockaddr_in)] = {0};
    int fd;
    if (replay) {
        if (take('A', "accept", s) < 0) return -1;
        if (get() != (uint64_t)s) diverged("the game took a connection on another descriptor");
        fd = (int)get();
        get_bytes(bytes, sizeof bytes);
        int null = open("/dev/null", O_RDWR | O_CLOEXEC);
        if (null != fd && fcntl(fd, F_GETFD) >= 0)
            replay_ends("diverged", "the descriptor of a new connection is in use");
        if (null != fd) {
            dup2(null, fd);
            close(null);
        }
        if (address && length) {
            memcpy(address, bytes, *length < sizeof bytes ? *length : sizeof bytes);
            *length = sizeof bytes;
        }
    } else {
        fd = accept(s, address, length);
        if (recorder >= 0) {
            if (fd < 0) {
                int error = errno;
                put_error(s, error);
                errno = error;
            } else {
                if (address && length)
                    memcpy(bytes, address, *length < sizeof bytes ? *length : sizeof bytes);
                put_tag('A');
                put((uint64_t)s);
                put((uint64_t)fd);
                put_bytes(bytes, sizeof bytes);
            }
            flush_record();
        }
    }
    if (fd >= 0 && fd < MAX_FDS) {
        connection[fd] = ++accepted;
        if (replay) show('O', accepted, "", 0);
    }
    return fd;
}

static ssize_t tt_read(int fd, void *to, size_t n)
{
    if (!is_connection(fd) || !is_steady()) return read(fd, to, n);
    if (replay) {
        if (take('R', "read", fd) < 0) return -1;
        if ((int)get() != fd) replay_ends("diverged", "the game read from another player");
        size_t length = get();
        if (length > n) replay_ends("diverged", "the game read less at once");
        get_bytes(to, length);
        return (ssize_t)length;
    }
    ssize_t result = read(fd, to, n);
    if (result < 0) {
        int error = errno;
        put_error(fd, error);
        errno = error;
    } else {
        put_tag('R');
        put((uint64_t)fd);
        put((uint64_t)result);
        put_bytes(to, (size_t)result);
        flush_record(); /* before the game acts on it, in case that crashes the game */
    }
    return result;
}

static ssize_t tt_write(int fd, const void *from, size_t n)
{
    if (!is_connection(fd) || !is_steady()) return write(fd, from, n);
    hash(&fd, sizeof fd);
    hash(from, n);
    if (replay) {
        static const unsigned char *counted_from;
        if (counted_from != replay) {
            counted_from = replay;
            writes_since = 0;
        }
        uint64_t k = writes_since++;
        /* Without an entry of its own, the write wrote everything. */
        size_t wrote = n;
        if (next_is('W') || next_is('X')) {
            const unsigned char *entry = replay;
            skip(1);
            if (get() == k) {
                if (get() != (uint64_t)fd) diverged("the game wrote to another player");
                uint64_t value = get();
                if (*entry == 'X') {
                    errno = (int)value;
                    return -1;
                }
                wrote = (size_t)value;
            } else {
                replay = entry; /* a later write's */
                skip(0);
            }
        }
        show('W', connection[fd], from, (uint32_t)(wrote < n ? wrote : n));
        return (ssize_t)wrote;
    }
    uint64_t k = quiet_writes();
    ssize_t result = write(fd, from, n);
    if (result < 0) {
        int error = errno;
        put_tag('X');
        put(k);
        put((uint64_t)fd);
        put((uint64_t)error);
        errno = error;
    } else if ((size_t)result != n) {
        put_tag('W');
        put(k);
        put((uint64_t)fd);
        put((uint64_t)result);
    }
    return result;
}

static int tt_close(int fd)
{
    if (is_connection(fd)) {
        if (replay) show('C', connection[fd], "", 0);
        connection[fd] = 0;
        /* A frozen copy has this connection open too, and the player would wait for ever. */
        if (control >= 0) shutdown(fd, SHUT_RDWR);
    }
    return close(fd);
}

static int tt_getpeername(int fd, struct sockaddr *address, socklen_t *length)
{
    unsigned char bytes[sizeof(struct sockaddr_in)] = {0};
    if (!is_steady()) return getpeername(fd, address, length);
    size_t n = *length < sizeof bytes ? *length : sizeof bytes;
    if (replay) {
        if (take('N', "getpeername", fd) < 0) return -1;
        if (get() != (uint64_t)fd) diverged("the game asked about another connection");
        get_bytes(bytes, sizeof bytes);
        memcpy(address, bytes, n);
        return 0;
    }
    if (getpeername(fd, address, length) < 0) {
        int error = errno;
        put_error(fd, error);
        errno = error;
        return -1;
    }
    memcpy(bytes, address, n);
    put_tag('N');
    put((uint64_t)fd);
    put_bytes(bytes, sizeof bytes);
    return 0;
}

static struct hostent *tt_gethostbyaddr(const void *address, socklen_t length, int type)
{
    static char name[NI_MAXHOST];
    static char *no_more[] = {NULL}, *addresses[2];
    static unsigned char number[sizeof(struct in6_addr)];
    static struct hostent found;
    if (!is_steady()) return gethostbyaddr(address, length, type);
    if (replay) {
        take('G', "gethostbyaddr", -1);
        size_t n = get();
        if (n >= sizeof name) replay_ends("diverged", "a host name is too long");
        get_bytes(name, n);
        name[n] = '\0';
        /* The game reads only the name, but AddressSanitizer checks all of it. */
        memcpy(number, address, length < sizeof number ? length : sizeof number);
        addresses[0] = (char *)number;
        found = (struct hostent){name, no_more, type, (int)length, addresses};
        return n ? &found : NULL;
    }
    struct hostent *result = gethostbyaddr(address, length, type);
    size_t n = result ? strlen(result->h_name) : 0;
    put_tag('G');
    put(n);
    if (n) put_bytes(result->h_name, n);
    return result;
}

/* Nobody connects to a replay, so it needs no port. */
static int tt_bind(int s, const struct sockaddr *address, socklen_t length)
{
    return replay ? 0 : bind(s, address, length);
}

static int tt_listen(int s, int backlog) { return replay ? 0 : listen(s, backlog); }

/*
 * The game unblocks its signals right after the sleep that ends a pulse. A stop that came
 * after sigpending, e.g. while flushing the recording, has no S entry yet. Keep that signal
 * blocked until the next sample. Otherwise the server can exit a pulse ahead of its replay.
 * Outside recording, preserve the normal signal handling of the game and of a replay.
 */
static int tt_sigsetmask(int mask)
{
    if (mask != 0 || !is_steady()) return sigsetmask(mask);
    int block = 0;
    for (int i = 0; i < STOP_SIGNALS; i++) block |= sigmask(stop_signals[i]);
    int keep = recorder >= 0 ? block & ~recorded_stops : 0;
    recorded_stops = 0;
    int old = sigsetmask(keep);
    if (keep != block) sigsetmask(block);
    return old;
}

static long tt_random(void)
{
    if (is_steady()) hash("r", 1);
    return random();
}

static int tt_rand(void)
{
    if (is_steady()) hash("R", 1);
    return rand();
}

/*
 * The end of the game, by exit() or by abort(), which the game calls after a crash: the last pulse
 * gets its fingerprint, even if it did nothing, and the recording all that it was told. A recording
 * without it stops where its server was killed, by a signal that the game does not catch.
 */
static void last_pulse(void)
{
    if (recorder >= 0) {
        put_tag('H');
        put(pulse_hash);
        flush_record();
    } else if (replay) {
        /* What the game would have done after its server was killed is not known. */
        if (replay >= replay_end) replay_ends("end", "");
        /* Otherwise the game ends here or before the recording does, which `tw` tells apart. */
        if (!next_is('H')) return;
        skip(1);
        if (get() != pulse_hash) diverged("the game did something else than in the recording");
    }
}

__attribute__((destructor)) static void finish(void) { last_pulse(); }

static void tt_abort(void)
{
    last_pulse();
    abort();
}

/* The sanitizers have their own allocator, and look for such reads themselves. */
#if !defined(TW_SANITIZE)
extern void *operator_new(size_t) __asm__("__Znwm");
extern void *operator_new_array(size_t) __asm__("__Znam");

static void *tt_new(size_t n)
{
    void *p = is_steady() ? calloc(1, n ? n : 1) : NULL;
    return p ? p : operator_new(n);
}

static void *tt_new_array(size_t n)
{
    void *p = is_steady() ? calloc(1, n ? n : 1) : NULL;
    return p ? p : operator_new_array(n);
}

static void *tt_realloc(void *old, size_t n)
{
    if (!is_steady()) return realloc(old, n);
    size_t had = old ? malloc_size(old) : 0;
    char *p = realloc(old, n);
    size_t has = p ? malloc_size(p) : 0;
    if (has > had) memset(p + had, 0, has - had);
    return p;
}
#endif

#define INTERPOSE(ours, theirs) {(const void *)(ours), (const void *)(theirs)}

__attribute__((used, section("__DATA,__interpose"))) static struct {
    const void *ours, *theirs;
} interposed[] = {
    INTERPOSE(tt_gettimeofday, gettimeofday),
    INTERPOSE(tt_time, time),
    INTERPOSE(tt_select, select),
    INTERPOSE(tt_accept, accept),
    INTERPOSE(tt_read, read),
    INTERPOSE(tt_write, write),
    INTERPOSE(tt_close, close),
    INTERPOSE(tt_getpeername, getpeername),
    INTERPOSE(tt_gethostbyaddr, gethostbyaddr),
    INTERPOSE(tt_bind, bind),
    INTERPOSE(tt_listen, listen),
    INTERPOSE(tt_sigsetmask, sigsetmask),
    INTERPOSE(tt_random, random),
    INTERPOSE(tt_rand, rand),
    INTERPOSE(tt_abort, abort),
#if !defined(TW_SANITIZE)
    INTERPOSE(tt_new, operator_new),
    INTERPOSE(tt_new_array, operator_new_array),
    INTERPOSE(tt_realloc, realloc),
#endif
};

static void fail(const char *what)
{
    complain("%s: %s", what, strerror(errno));
    _exit(72);
}

static void load_replay(const char *path)
{
    struct stat s;
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0 || fstat(fd, &s) < 0) fail(path);
    unsigned char *bytes = malloc((size_t)s.st_size + 1);
    size_t have = 0;
    while (bytes && have < (size_t)s.st_size) {
        ssize_t n = read(fd, bytes + have, (size_t)s.st_size - have);
        if (n <= 0) fail(path);
        have += (size_t)n;
    }
    close(fd);
    size_t magic = sizeof MAGIC - 1;
    if (!bytes || have < magic || memcmp(bytes, MAGIC, magic) != 0) {
        errno = EINVAL;
        fail(path);
    }
    replay_start = bytes;
    replay = bytes + magic;
    replay_end = bytes + have;
    steady = (int64_t)get();
    skip(get()); /* `tw` has joined the files, so there is none to continue */
    get();
}

/* Where `tw` reads how far the replay got, also after a crash. */
static void keep_progress(const char *path)
{
    int fd = open(path, O_RDWR | O_CLOEXEC);
    if (fd < 0 || ftruncate(fd, 2 * sizeof *replayed) < 0) fail(path);
    void *shared = mmap(NULL, 2 * sizeof *replayed, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (shared == MAP_FAILED) fail(path);
    replayed = shared;
}

__attribute__((constructor)) static void start(void)
{
    const char *timeline = getenv("TW_TIMELINE"), *record = getenv("TW_RECORD"),
               *recording = getenv("TW_REPLAY"), *stop = getenv("TW_STOP_AT"),
               *watching = getenv("TW_WATCH"), *progress = getenv("TW_REPLAYED");
    if (!timeline && !record && !recording) return;

    struct rlimit limit;
    if (getrlimit(RLIMIT_NOFILE, &limit) == 0 && limit.rlim_cur < 2 * MAX_FDS) {
        limit.rlim_cur = 2 * MAX_FDS; /* for the descriptors from OWN_FDS */
        setrlimit(RLIMIT_NOFILE, &limit);
    }
    /* Move what `tw` passed on out of the way, so that a replay sees the same numbers. */
    int from_tw = timeline ? atoi(timeline) : -1;
    int to_watch = recording && watching ? atoi(watching) : -1;
    for (int fd = 3; fd < OWN_FDS; fd++) {
        int flags = fcntl(fd, F_GETFD);
        if (flags < 0) continue;
        int high = fcntl(fd, F_DUPFD, OWN_FDS);
        if (high < 0) fail("moving descriptors");
        if (fd == from_tw) control = high;
        if (fd == to_watch) watch = high;
        if (fd == from_tw || fd == to_watch) flags |= FD_CLOEXEC;
        fcntl(high, F_SETFD, flags);
        close(fd);
    }
    if (timeline && control < 0) {
        errno = EBADF;
        fail("TW_TIMELINE");
    }
    steady = real_now();
    pulse_hash = HASH_START;
    if (recording) {
        if (progress) keep_progress(progress);
        load_replay(recording);
        if (stop) stop_at = strtoul(stop, NULL, 10);
        if (watch >= 0) {
            int yes = 1;
            setsockopt(watch, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes);
            show('H', 1, "", 0);
        }
    } else if (record && open_record(record, "", 0) < 0) {
        fail(record);
    }
    /* Not for the programs that the game starts. */
    unsetenv("TW_TIMELINE");
    unsetenv("TW_RECORD");
    unsetenv("TW_REPLAY");
    unsetenv("TW_REPLAYED");
    unsetenv("TW_STOP_AT");
    unsetenv("TW_WATCH");
}
