/* Loaded into the server (interpose.h) with lockstep.c, which says what random() gave. This says
 * between which bounds a number was wanted, and the same of the server's other generator. And it writes
 * a line for each name by which somebody looked for a person and found nobody. Only on Linux with an
 * x86-64 processor.
 *
 * ASKED   where these are in the program, in this order: number, dice, number_range, number_percent,
 *         rgiState, get_char_room_vis, get_char_vis_world, get_char_vis, get_char_linear. Hex
 *         addresses from nm. Without it this library does nothing.
 *
 * The server calls its own functions directly, so nothing can come in between. Instead each of
 * these begins with a jump to one here, which then does the same: it is compiled from the
 * server's own patched files. */

#include "config.h"
#include <link.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#define MIN asked_min
#define MAX asked_max
#define number asked_number
#define dice asked_dice
#define slog asked_slog
#include "util_num.c"
#undef number
#undef dice
#undef slog

/* That is where the state is in the server: an array becomes a pointer to one. */
#define rgiState (*asked_state)
#define number_range asked_number_range
#define number_percent asked_number_percent
#define init_mm asked_init_mm
#define number_mm asked_number_mm
#include "xrand.c"
#undef number_range
#undef number_percent

void asked_slog(const char *text) { fprintf(stderr, "%s\n", text); }

/* In lockstep.c. The next numbers from random() are wanted between these. */
extern "C" void draws_between(int from, int to);
extern "C" void draws_anything(void);
/* The other generator has given this. */
extern "C" void drew_second(int value, int from, int to);

static int say_number(int from, int to)
{
    draws_between(from, to);
    int drawn = asked_number(from, to);
    draws_anything();
    return drawn;
}

static int say_dice(int count, int size)
{
    draws_between(1, size);
    int sum = asked_dice(count, size);
    draws_anything();
    return sum;
}

static int say_number_range(int from, int to)
{
    int drawn = asked_number_range(from, to);
    if (from < to) drew_second(drawn, from, to);
    return drawn;
}

static int say_number_percent(void)
{
    int drawn = asked_number_percent();
    drew_second(drawn, 1, 100);
    return drawn;
}

static int where(struct dl_phdr_info *program, size_t, void *at)
{
    *(size_t *)at = program->dlpi_addr;
    return 1; /* the program comes first */
}

const size_t JUMP = 12;

static void may_change(size_t from, int how)
{
    size_t page = sysconf(_SC_PAGESIZE), start = from / page * page;
    if (mprotect((void *)start, from + JUMP - start, how) != 0) {
        perror("asked: mprotect");
        _exit(1);
    }
}

/* mov $there, %rax; jmp *%rax */
static void write_jump(size_t from, void *there)
{
    unsigned char code[JUMP] = {0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0};
    memcpy(code + 2, &there, sizeof there);
    memcpy((void *)from, code, sizeof code);
}

static void jump(size_t from, void *there)
{
    may_change(from, PROT_READ | PROT_WRITE | PROT_EXEC);
    write_jump(from, there);
    may_change(from, PROT_READ | PROT_EXEC);
}

/* Here the server's own function does the work: it has its own beginning again as long as it runs. */
struct watched {
    size_t at;
    void *mine;
    unsigned char own[JUMP];
};
static watched in_the_room, in_the_world, in_both, in_a_line;

/* So its page stays open to be changed: what jumps from there must be in place before. */
static void watch(watched &one, size_t at, void *mine)
{
    one.at = at;
    one.mine = mine;
    memcpy(one.own, (void *)at, JUMP);
    may_change(at, PROT_READ | PROT_WRITE | PROT_EXEC);
    write_jump(at, mine);
}

struct char_data;

/* How many of them run. What one calls to find somebody says nothing: whoever is not in the room may
 * be in the world. */
static int looking;

template <typename F> static F begins(const watched &one)
{
    memcpy((void *)one.at, one.own, JUMP);
    looking++;
    return (F)one.at;
}

static char_data *found(const watched &one, const char *name, char_data *whom)
{
    write_jump(one.at, one.mine);
    looking--;
    if (!whom && !looking) fprintf(stderr, "finds nobody: %s\n", name);
    return whom;
}

typedef char_data *look(char_data *who, char *name);
typedef char_data *look_and_count(char_data *who, char *name, int *count);
typedef char_data *look_along(char_data *who, const char *name, int *range, int *way);

static char_data *say_in_the_room(char_data *who, char *name)
{
    return found(in_the_room, name, begins<look *>(in_the_room)(who, name));
}

static char_data *say_in_the_world(char_data *who, char *name, int *count)
{
    return found(in_the_world, name, begins<look_and_count *>(in_the_world)(who, name, count));
}

static char_data *say_in_both(char_data *who, char *name)
{
    return found(in_both, name, begins<look *>(in_both)(who, name));
}

static char_data *say_in_a_line(char_data *who, const char *name, int *range, int *way)
{
    return found(in_a_line, name, begins<look_along *>(in_a_line)(who, name, range, way));
}

__attribute__((constructor)) static void set_up(void)
{
    const char *places = getenv("ASKED");
    size_t slide = 0, at[9];
    if (!places) return;
    dl_iterate_phdr(where, &slide);
    const char *rest = places;
    for (int one = 0; one < 9; one++) {
        int read = 0;
        if (sscanf(rest, "%zx%n", &at[one], &read) != 1) {
            fprintf(stderr, "asked: %s\n", places);
            _exit(1);
        }
        rest += read;
    }
    jump(slide + at[0], (void *)say_number);
    jump(slide + at[1], (void *)say_dice);
    jump(slide + at[2], (void *)say_number_range);
    jump(slide + at[3], (void *)say_number_percent);
    asked_state = (int(*)[2 + 55])(slide + at[4]);
    watch(in_the_room, slide + at[5], (void *)say_in_the_room);
    watch(in_the_world, slide + at[6], (void *)say_in_the_world);
    watch(in_both, slide + at[7], (void *)say_in_both);
    watch(in_a_line, slide + at[8], (void *)say_in_a_line);
    /* A shell that the server runs loads this too. */
    unsetenv("ASKED");
}
