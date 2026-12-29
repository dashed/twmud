/* Records the file operations of a program, and can kill it before the Nth one.
 *
 * Loaded into an unmodified program (interpose.h), so what it records is what the program
 * does, not what its source seems to say.
 *
 *   FILEOPS_LOG    append one JSON line per operation to this file
 *   FILEOPS_KILL   SIGKILL this process before operation number N (from 1)
 *   FILEOPS_SIGNAL the signal to use for that instead of SIGKILL
 *   FILEOPS_FAIL   make operation number N fail: a flush as on a full disk, and a rename or an
 *                  fsync as on a broken one, without doing it. An fopen goes well, but the disk
 *                  is full from then on, until that file is closed
 *                  KILL and FAIL can also be a part of a path. Then it is the first operation on
 *                  such a file, or each one, from when the variable is set
 *   FILEOPS_BREAK  before operation number N, which must be the rename that puts a finished
 *                  save in place, rename the last save to NAME.bak, as the original did
 *   FILEOPS_LINKS record the hard links used in two-file transfers
 *   FILEOPS_REFUSE_PAIR refuse the first two unlinks of this exact path
 *   FILEOPS_WATCH  LETTER/NAME of a character: only count and record operations on its
 *                  save files, and add the state of all five files after each one. Or ./NAME, for a
 *                  file in the folder that the program is in, which has only NAME and NAME.tmp
 *
 * In a server that can be replayed (runner/native/timetravel.c), a line also has "pulse":
 * `tw replay --at PULSE` stops just before the pulse of that operation.
 *
 * A line: {"n":3,"op":"rename","a":"..","b":"..","ok":true,"files":{..}}
 * where files maps live, tmp, bak, god and crash to null or [size, hash]. A kill is logged as
 * op "kill", so the reader sees the files as the dead process left them. */
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

#ifdef __APPLE__
#include <copyfile.h>
#include <sys/clonefile.h>
#endif

#include "interpose.h"

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static int count;

/* The save being written: the server writes one at a time. */
static FILE *writing;
static int flushed;
static char writing_path[1024];

static int watched(const char *a, const char *b)
{
    const char *watch = getenv("FILEOPS_WATCH");
    if (!watch) return 1;
    /* eqlist.d holds a readable list of items that nothing reads back. */
    if (a && strstr(a, "eqlist.d")) return 0;
    const char *name = strrchr(watch, '/') + 1; /* panic.d has no LETTER */
    return (a && strstr(a, name)) || (b && strstr(b, name));
}

/* [size, FNV-1a hash], or null when the file does not exist. */
static void describe(char *out, size_t max, const char *dir, const char *name, const char *suffix)
{
    char path[1024], buf[8192];
    uint32_t hash = 2166136261u;
    size_t size = 0;
    ssize_t n;
    snprintf(path, sizeof path, "%s/%s%s", dir, name, suffix);
    int fd = REAL(open)(path, O_RDONLY);
    if (fd < 0) {
        snprintf(out, max, "null");
        return;
    }
    while ((n = read(fd, buf, sizeof buf)) > 0) {
        size += n;
        for (ssize_t i = 0; i < n; i++) hash = (hash ^ (unsigned char)buf[i]) * 16777619u;
    }
    close(fd);
    snprintf(out, max, "[%zu,%u]", size, hash);
}

static int disk_is_full;

/* No file can grow while it is, and all else goes well, an fsync and a close too. */
static void fill_disk(int full)
{
    struct rlimit most;
    getrlimit(RLIMIT_FSIZE, &most);
    most.rlim_cur = full ? 0 : most.rlim_max;
    signal(SIGXFSZ, SIG_IGN);
    if (setrlimit(RLIMIT_FSIZE, &most)) abort();
}

static void record(int n, const char *op, const char *a, const char *b, int ok)
{
    const char *log = getenv("FILEOPS_LOG");
    if (!log) return;
    char line[4096], files[512] = "", pulse[32] = "";
    unsigned long (*tw_pulse)(void) = (unsigned long (*)(void))dlsym(RTLD_DEFAULT, "tw_pulse");
    if (tw_pulse) snprintf(pulse, sizeof pulse, ",\"pulse\":%lu", tw_pulse());
    const char *watch = getenv("FILEOPS_WATCH");
    if (watch) {
        char live[64], tmp[64], bak[64], god[64], crash[64];
        const char *folder = watch[0] == '.' ? "." : "players.d";
        describe(live, sizeof live, folder, watch, "");
        describe(tmp, sizeof tmp, folder, watch, ".tmp");
        describe(bak, sizeof bak, "players.d", watch, ".bak");
        describe(god, sizeof god, "gods.d", watch, "");
        describe(crash, sizeof crash, "panic.d", strrchr(watch, '/') + 1, "");
        snprintf(files, sizeof files,
                 ",\"files\":{\"live\":%s,\"tmp\":%s,\"bak\":%s,\"god\":%s,\"crash\":%s}",
                 live, tmp, bak, god, crash);
    }
    int len = snprintf(line, sizeof line, "{\"n\":%d%s,\"op\":\"%s\",\"a\":\"%s\",\"b\":\"%s\",\"ok\":%s%s}\n",
                       n, pulse, op, a ? a : "", b ? b : "", ok ? "true" : "false", files);
    int fd = REAL(open)(log, O_WRONLY | O_APPEND | O_CREAT, 0600);
    if (disk_is_full) fill_disk(0);
    if (fd < 0 || write(fd, line, len) != len) abort();
    if (disk_is_full) fill_disk(1);
    close(fd);
}

/* Whether this operation is the one that a variable names: by its number, or by its files. */
static int chosen(const char *which, int n, const char *a, const char *b)
{
    if (!which || !*which) return 0;
    if (*which >= '0' && *which <= '9') return atoi(which) == n;
    return (a && strstr(a, which)) || (b && strstr(b, which));
}

/* Count an operation, and die here if it is the chosen one. */
static int begin(const char *a, const char *b)
{
    if (!watched(a, b)) return 0;
    const char *kill_at = getenv("FILEOPS_KILL");
    pthread_mutex_lock(&lock);
    int n = ++count;
    if (chosen(kill_at, n, a, b)) {
        const char *with = getenv("FILEOPS_SIGNAL");
        record(n, "kill", a, b, 1);
        pthread_mutex_unlock(&lock); /* the handler may use files */
        raise(with ? atoi(with) : SIGKILL);
        pause();
    }
    pthread_mutex_unlock(&lock);
    return n;
}

/* Whether this is the operation that is to fail. */
static int fails(int n, const char *a, const char *b)
{
    if (!n || !chosen(getenv("FILEOPS_FAIL"), n, a, b)) return 0;
    errno = EIO;
    return 1;
}

static int end(int n, const char *op, const char *a, const char *b, int result)
{
    int saved = errno;
    if (n) record(n, op, a, b, result == 0);
    errno = saved;
    return result;
}

/* Only the paired-save recording includes private hard links. */
static int my_link(const char *a, const char *b)
{
    if (!getenv("FILEOPS_LINKS")) return REAL(link)(a, b);
    int n = begin(a, b);
    return end(n, "link", a, b, fails(n, a, b) ? -1 : REAL(link)(a, b));
}
INTERPOSE(my_link, link);

static int my_linkat(int src, const char *a, int dst, const char *b, int flags)
{
    if (!getenv("FILEOPS_LINKS")) return REAL(linkat)(src, a, dst, b, flags);
    int n = begin(a, b);
    return end(n, "link", a, b, fails(n, a, b) ? -1 : REAL(linkat)(src, a, dst, b, flags));
}
INTERPOSE(my_linkat, linkat);

static int my_rename(const char *a, const char *b)
{
    int n = begin(a, b);
    const char *break_at = getenv("FILEOPS_BREAK");
    if (n && break_at && atoi(break_at) == n) {
        char bak[1024];
        snprintf(bak, sizeof bak, "%s.bak", b);
        end(n, "rename", b, bak, REAL(rename)(b, bak));
        n = begin(a, b);
    }
    return end(n, "rename", a, b, fails(n, a, b) ? -1 : REAL(rename)(a, b));
}
INTERPOSE(my_rename, rename);

/* On macOS also sees remove(3), which calls unlink. */
/* Refuse both attempts to remove this particular source, then let
 * the holder of its receipt retry. No other operation is affected. */
static int refuses_source(const char *path)
{
    static unsigned refusals;
    const char *selected = getenv("FILEOPS_REFUSE_PAIR");
    if (!selected || strcmp(selected, path)) return 0;
    pthread_mutex_lock(&lock);
    int refuse = refusals < 2;
    if (refuse) refusals++;
    pthread_mutex_unlock(&lock);
    if (refuse) errno = EIO;
    return refuse;
}

static int my_unlink(const char *a)
{
    int n = begin(a, NULL);
    return end(n, "unlink", a, NULL, (refuses_source(a) || fails(n, a, NULL)) ? -1 : REAL(unlink)(a));
}
INTERPOSE(my_unlink, unlink);

#ifndef __APPLE__
/* glibc's remove(3) does not call unlink through the library. */
static int my_remove(const char *a)
{
    int n = begin(a, NULL);
    return end(n, "unlink", a, NULL, fails(n, a, NULL) ? -1 : REAL(remove)(a));
}
INTERPOSE(my_remove, remove);
#endif

static int my_unlinkat(int fd, const char *a, int flag)
{
    int n = begin(a, NULL);
    return end(n, "unlinkat", a, NULL, refuses_source(a) ? -1 : REAL(unlinkat)(fd, a, flag));
}
INTERPOSE(my_unlinkat, unlinkat);

static int my_rmdir(const char *a)
{
    int n = begin(a, NULL);
    return end(n, "rmdir", a, NULL, REAL(rmdir)(a));
}
INTERPOSE(my_rmdir, rmdir);

static int my_mkdir(const char *a, mode_t mode)
{
    int n = begin(a, NULL);
    return end(n, "mkdir", a, NULL, REAL(mkdir)(a, mode));
}
INTERPOSE(my_mkdir, mkdir);

static int my_symlink(const char *a, const char *b)
{
    int n = begin(a, b);
    return end(n, "symlink", a, b, REAL(symlink)(a, b));
}
INTERPOSE(my_symlink, symlink);

#ifdef __APPLE__
/* How Rust's fs::copy makes a file on macOS. */
static int my_fclonefileat(int from, int dir, const char *to, uint32_t flags)
{
    int n = begin(to, NULL);
    return end(n, "clone", to, NULL, fclonefileat(from, dir, to, flags));
}
INTERPOSE(my_fclonefileat, fclonefileat);

static int my_fcopyfile(int from, int to, copyfile_state_t state, copyfile_flags_t flags)
{
    int n = begin("", NULL);
    return end(n, "copy", "", NULL, fcopyfile(from, to, state, flags) < 0 ? -1 : 0);
}
INTERPOSE(my_fcopyfile, fcopyfile);
#endif

/* macOS does not hand DYLD_INSERT_LIBRARIES to its own programs, such as the shell and cp
 * that the server runs, so their file operations are not recorded. On Linux they are not
 * either: LD_PRELOAD is taken away while the command runs. */
static int my_system(const char *command)
{
    int n = begin(command, NULL);
#ifdef __APPLE__
    int result = system(command);
#else
    char *preload = getenv("LD_PRELOAD");
    preload = preload ? strdup(preload) : NULL;
    unsetenv("LD_PRELOAD");
    int result = REAL(system)(command);
    if (preload) setenv("LD_PRELOAD", preload, 1);
    free(preload);
#endif
    return end(n, "system", command, NULL, result);
}
INTERPOSE(my_system, system);

/* Only sees a new file being made. fopen does not come through here. */
static int my_open(const char *path, int flags, ...)
{
    va_list rest;
    va_start(rest, flags);
    int mode = flags & O_CREAT ? va_arg(rest, int) : 0;
    va_end(rest);
    int n = flags & O_CREAT ? begin(path, NULL) : 0;
    int fd = REAL(open)(path, flags, mode);
    end(n, "create", path, NULL, fd < 0 ? -1 : 0);
    return fd;
}
INTERPOSE(my_open, open);

#ifndef __APPLE__
/* What Rust's File::create calls on Linux. */
static int my_open64(const char *path, int flags, ...)
{
    va_list rest;
    va_start(rest, flags);
    int mode = flags & O_CREAT ? va_arg(rest, int) : 0;
    va_end(rest);
    int n = flags & O_CREAT ? begin(path, NULL) : 0;
    int fd = REAL(open64)(path, flags, mode);
    end(n, "create", path, NULL, fd < 0 ? -1 : 0);
    return fd;
}
INTERPOSE(my_open64, open64);
#endif

static int ends_with(const char *path, const char *end)
{
    size_t length = strlen(path), tail = strlen(end);
    return length > tail && !strcmp(path + length - tail, end);
}

/* Of a file, of a folder with files of the watched character, or of the backups of all. */
static int watch_flush(int fd, int (*flush)(int))
{
    char path[1024], players[1024], gods[1024], mail[1024], here[1024];
#ifdef __APPLE__
    if (fcntl(fd, F_GETPATH, path) < 0) path[0] = 0;
#else
    char link[64];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t len = readlink(link, path, sizeof path - 1);
    path[len < 0 ? 0 : len] = 0;
#endif
    const char *watch = getenv("FILEOPS_WATCH");
    int of_it = 0;
    if (watch) {
        int letter = strrchr(watch, '/') - watch;
        snprintf(players, sizeof players, "/players.d/%.*s", letter, watch);
        snprintf(gods, sizeof gods, "/gods.d/%.*s", letter, watch);
        snprintf(mail, sizeof mail, "/mail/%.*s", letter, watch);
        of_it = ends_with(path, players) || ends_with(path, gods) || ends_with(path, mail) ||
                ends_with(path, "/panic.d") || ends_with(path, "/character-backups") ||
                (watch[0] == '.' && getcwd(here, sizeof here) && !strcmp(path, here));
    }
    int n = of_it ? begin(NULL, watch) : begin(path, NULL);
    return end(n, "fsync", path, NULL, fails(n, path, NULL) ? -1 : flush(fd));
}

static int my_fsync(int fd) { return watch_flush(fd, REAL(fsync)); }
INTERPOSE(my_fsync, fsync);

#ifdef __APPLE__
/* Rust's File::sync_all uses F_FULLFSYNC here. Keep this the operation the
 * program asked for, with the same recorder and fault points as fsync. */
static int full_flush(int fd) { return fcntl(fd, F_FULLFSYNC); }

__attribute__((used)) static int watch_full_flush(int fd)
{
    return watch_flush(fd, full_flush);
}

/* fcntl is variadic. Other commands take no extra argument, an integer,
 * or a pointer. Pass all of them straight on, without fetching a vararg
 * that need not exist or changing the caller's registers or stack. */
#define AS_TEXT_(n) #n
#define AS_TEXT(n) AS_TEXT_(n)
extern int fileops_fcntl(int, int, ...);
__asm__(".text\n.p2align 2\n.private_extern _fileops_fcntl\n_fileops_fcntl:\n"
#if defined(__aarch64__)
        "cmp w1, #" AS_TEXT(F_FULLFSYNC) "\n"
        "b.ne 1f\nb _watch_full_flush\n1: b _fcntl\n"
#elif defined(__x86_64__)
        "cmpl $" AS_TEXT(F_FULLFSYNC) ", %esi\n"
        "jne 1f\njmp _watch_full_flush\n1: jmp _fcntl\n"
#else
#error "missing Darwin fcntl argument forwarding"
#endif
);
INTERPOSE(fileops_fcntl, fcntl);
#endif

static FILE *my_fopen(const char *path, const char *mode)
{
    int n = mode[0] == 'r' ? 0 : begin(path, NULL);
    FILE *f = REAL(fopen)(path, mode);
    if (n && f && getenv("FILEOPS_WATCH")) {
        writing = f;
        flushed = 0;
        snprintf(writing_path, sizeof writing_path, "%s", path);
        if (fails(n, path, NULL)) fill_disk(disk_is_full = 1);
    }
    end(n, "open", path, NULL, f ? 0 : -1);
    return f;
}
INTERPOSE(my_fopen, fopen);

static int my_fflush(FILE *f)
{
    int n = f && f == writing ? begin(writing_path, NULL) : 0;
    int broken = fails(n, writing_path, NULL);
    if (n) flushed = 1;
    if (broken) close(fileno(f)); /* the write gets EBADF */
    int result = REAL(fflush)(f);
    /* If an fseek has written all of it, there is no write left that could fail. */
    return end(n, "flush", writing_path, NULL, broken ? EOF : result);
}
INTERPOSE(my_fflush, fflush);

/* What nobody has flushed is written here. */
static int my_fclose(FILE *f)
{
    int n = f == writing && !flushed ? begin(writing_path, NULL) : 0;
    int is_it = f == writing;
    if (is_it) writing = NULL;
    if (fails(n, writing_path, NULL)) close(fileno(f));
    int result = REAL(fclose)(f);
    if (is_it && disk_is_full) fill_disk(disk_is_full = 0);
    return end(n, "flush", writing_path, NULL, result);
}
INTERPOSE(my_fclose, fclose);
