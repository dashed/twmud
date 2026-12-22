/* Records the file operations of a program, and can kill it before the Nth one.
 *
 * Loaded with DYLD_INSERT_LIBRARIES into an unmodified program (macOS only), so what it
 * records is what the program does, not what its source seems to say.
 *
 *   FILEOPS_LOG    append one JSON line per operation to this file
 *   FILEOPS_KILL   SIGKILL this process before operation number N (from 1)
 *   FILEOPS_SIGNAL the signal to use for that instead of SIGKILL
 *   FILEOPS_FAIL   make operation number N, which must be a flush, fail as on a full disk
 *   FILEOPS_BREAK  before operation number N, which must be the rename that puts a finished
 *                  save in place, rename the last save to NAME.bak, as the original did
 *   FILEOPS_WATCH  LETTER/NAME of a character: only count and record operations on its
 *                  save files, and add the state of all five files after each one
 *
 * In a server that can be replayed (runner/native/timetravel.c), a line also has "pulse":
 * `tw replay --at PULSE` stops just before the pulse of that operation.
 *
 * A line: {"n":3,"op":"rename","a":"..","b":"..","ok":true,"files":{..}}
 * where files maps live, tmp, bak, god and crash to null or [size, hash]. A kill is logged as
 * op "kill", so the reader sees the files as the dead process left them. */
#include <copyfile.h>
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
#include <sys/clonefile.h>
#include <sys/stat.h>
#include <unistd.h>

#define INTERPOSE(mine, theirs)                                                             \
    __attribute__((used)) static struct { const void *m, *t; } interpose_##theirs           \
        __attribute__((section("__DATA,__interpose"))) = {(const void *)&mine, (const void *)&theirs}

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static int count;

/* The save being written: the server writes one at a time. */
static FILE *writing;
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
    int fd = open(path, O_RDONLY);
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
        describe(live, sizeof live, "players.d", watch, "");
        describe(tmp, sizeof tmp, "players.d", watch, ".tmp");
        describe(bak, sizeof bak, "players.d", watch, ".bak");
        describe(god, sizeof god, "gods.d", watch, "");
        describe(crash, sizeof crash, "panic.d", strrchr(watch, '/') + 1, "");
        snprintf(files, sizeof files,
                 ",\"files\":{\"live\":%s,\"tmp\":%s,\"bak\":%s,\"god\":%s,\"crash\":%s}",
                 live, tmp, bak, god, crash);
    }
    int len = snprintf(line, sizeof line, "{\"n\":%d%s,\"op\":\"%s\",\"a\":\"%s\",\"b\":\"%s\",\"ok\":%s%s}\n",
                       n, pulse, op, a ? a : "", b ? b : "", ok ? "true" : "false", files);
    int fd = open(log, O_WRONLY | O_APPEND | O_CREAT, 0600);
    if (fd < 0 || write(fd, line, len) != len) abort();
    close(fd);
}

/* Count an operation, and die here if it is the chosen one. */
static int begin(const char *a, const char *b)
{
    if (!watched(a, b)) return 0;
    const char *kill_at = getenv("FILEOPS_KILL");
    pthread_mutex_lock(&lock);
    int n = ++count;
    if (kill_at && atoi(kill_at) == n) {
        const char *with = getenv("FILEOPS_SIGNAL");
        record(n, "kill", a, b, 1);
        pthread_mutex_unlock(&lock); /* the handler may use files */
        raise(with ? atoi(with) : SIGKILL);
        pause();
    }
    pthread_mutex_unlock(&lock);
    return n;
}

static int end(int n, const char *op, const char *a, const char *b, int result)
{
    int saved = errno;
    if (n) record(n, op, a, b, result == 0);
    errno = saved;
    return result;
}

static int my_rename(const char *a, const char *b)
{
    int n = begin(a, b);
    const char *break_at = getenv("FILEOPS_BREAK");
    if (n && break_at && atoi(break_at) == n) {
        char bak[1024];
        snprintf(bak, sizeof bak, "%s.bak", b);
        end(n, "rename", b, bak, rename(b, bak));
        n = begin(a, b);
    }
    return end(n, "rename", a, b, rename(a, b));
}
INTERPOSE(my_rename, rename);

/* Also sees remove(3), which calls unlink. */
static int my_unlink(const char *a)
{
    int n = begin(a, NULL);
    return end(n, "unlink", a, NULL, unlink(a));
}
INTERPOSE(my_unlink, unlink);

static int my_unlinkat(int fd, const char *a, int flag)
{
    int n = begin(a, NULL);
    return end(n, "unlinkat", a, NULL, unlinkat(fd, a, flag));
}
INTERPOSE(my_unlinkat, unlinkat);

static int my_rmdir(const char *a)
{
    int n = begin(a, NULL);
    return end(n, "rmdir", a, NULL, rmdir(a));
}
INTERPOSE(my_rmdir, rmdir);

static int my_mkdir(const char *a, mode_t mode)
{
    int n = begin(a, NULL);
    return end(n, "mkdir", a, NULL, mkdir(a, mode));
}
INTERPOSE(my_mkdir, mkdir);

static int my_symlink(const char *a, const char *b)
{
    int n = begin(a, b);
    return end(n, "symlink", a, b, symlink(a, b));
}
INTERPOSE(my_symlink, symlink);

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

static int my_system(const char *command)
{
    int n = begin(command, NULL);
    return end(n, "system", command, NULL, system(command));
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
    int fd = open(path, flags, mode);
    end(n, "create", path, NULL, fd < 0 ? -1 : 0);
    return fd;
}
INTERPOSE(my_open, open);

static FILE *my_fopen(const char *path, const char *mode)
{
    int n = mode[0] == 'r' ? 0 : begin(path, NULL);
    FILE *f = fopen(path, mode);
    if (n && f && getenv("FILEOPS_WATCH")) {
        writing = f;
        snprintf(writing_path, sizeof writing_path, "%s", path);
    }
    end(n, "open", path, NULL, f ? 0 : -1);
    return f;
}
INTERPOSE(my_fopen, fopen);

static int my_fflush(FILE *f)
{
    int n = f && f == writing ? begin(writing_path, NULL) : 0;
    const char *fail_at = getenv("FILEOPS_FAIL");
    if (n && fail_at && atoi(fail_at) == n) close(fileno(f)); /* the write gets EBADF */
    return end(n, "flush", writing_path, NULL, fflush(f));
}
INTERPOSE(my_fflush, fflush);

static int my_fclose(FILE *f)
{
    if (f == writing) writing = NULL;
    return fclose(f);
}
INTERPOSE(my_fclose, fclose);
