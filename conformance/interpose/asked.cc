/* Loaded into the server (interpose.h) with lockstep.c, which says what random() gave. This says
 * between which bounds a number was wanted, and the same of the server's other generator. And it writes
 * what became of the names of people: each line that somebody types, by which names they are found while
 * it is carried out, and each name by which anybody looks for a person and finds nobody. Only on Linux
 * with an x86-64 processor.
 *
 * ASKED   where these are in the program, in this order: number, dice, number_range, number_percent,
 *         rgiState, get_char_room_vis, get_char_vis_world, get_char_vis, get_char_linear, get_char,
 *         get_char_room, command_interpreter. Hex addresses from nm. Without it this library does
 *         nothing.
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
static watched in_the_room, in_the_world, in_both, in_a_line, in_all, in_one_room, typed;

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
/* A line is carried out. One that it carries out in turn, as an alias does, belongs to it. */
static bool is_typed;

template <typename F> static F begins(const watched &one)
{
    memcpy((void *)one.at, one.own, JUMP);
    return (F)one.at;
}

static void ends(const watched &one) { write_jump(one.at, one.mine); }

template <typename F> static F looks(const watched &one)
{
    looking++;
    return begins<F>(one);
}

static char_data *misses(const watched &one)
{
    ends(one);
    looking--;
    return NULL;
}

static char_data *found(const watched &one, const char *name, char_data *whom)
{
    misses(one);
    if (looking) return whom;
    if (!whom) fprintf(stderr, "finds nobody: %s\n", name);
    else if (is_typed) fprintf(stderr, "finds: %s\n", name);
    return whom;
}

typedef char_data *look(char_data *who, char *name);
typedef char_data *look_and_count(char_data *who, char *name, int *count);
typedef char_data *look_along(char_data *who, const char *name, int *range, int *way);
typedef char_data *look_at_all(char *name);
typedef char_data *look_into(char *name, int room);
typedef void carry_out(char_data *who, char *line, int expand);

static char_data *say_in_the_room(char_data *who, char *name)
{
    return found(in_the_room, name, looks<look *>(in_the_room)(who, name));
}

static char_data *say_in_the_world(char_data *who, char *name, int *count)
{
    return found(in_the_world, name, looks<look_and_count *>(in_the_world)(who, name, count));
}

static char_data *say_in_both(char_data *who, char *name)
{
    return found(in_both, name, looks<look *>(in_both)(who, name));
}

static char_data *say_in_a_line(char_data *who, const char *name, int *range, int *way)
{
    return found(in_a_line, name, looks<look_along *>(in_a_line)(who, name, range, way));
}

static char_data *say_in_all(char *name)
{
    return found(in_all, name, looks<look_at_all *>(in_all)(name));
}

/* Whoever is not in that room is looked for elsewhere next: `switch`. */
static char_data *say_in_one_room(char *name, int room)
{
    char_data *whom = looks<look_into *>(in_one_room)(name, room);
    return whom ? found(in_one_room, name, whom) : misses(in_one_room);
}

static void say_typed(char_data *who, char *line, int expand)
{
    fprintf(stderr, "types: %s\n", line);
    is_typed = true;
    begins<carry_out *>(typed)(who, line, expand);
    is_typed = false;
    ends(typed);
    fprintf(stderr, "types: \n");
}

__attribute__((constructor)) static void set_up(void)
{
    const char *places = getenv("ASKED");
    size_t slide = 0, at[12];
    if (!places) return;
    dl_iterate_phdr(where, &slide);
    const char *rest = places;
    for (int one = 0; one < 12; one++) {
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
    watch(in_all, slide + at[9], (void *)say_in_all);
    watch(in_one_room, slide + at[10], (void *)say_in_one_room);
    watch(typed, slide + at[11], (void *)say_typed);
    /* A shell that the server runs loads this too. */
    unsetenv("ASKED");
}
