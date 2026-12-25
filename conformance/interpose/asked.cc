/* Loaded into the server (interpose.h) with lockstep.c, which says what random() gave. This says
 * between which bounds a number was wanted, and the same of the server's other generator. Only on
 * Linux with an x86-64 processor.
 *
 * ASKED   where the functions below are in the program, in that order, and then `rgiState`: hex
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

/* mov $there, %rax; jmp *%rax */
static void jump(size_t from, void *there)
{
    unsigned char code[12] = {0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0};
    size_t page = sysconf(_SC_PAGESIZE), start = from / page * page;
    size_t length = from + sizeof code - start;
    memcpy(code + 2, &there, sizeof there);
    if (mprotect((void *)start, length, PROT_READ | PROT_WRITE | PROT_EXEC) != 0) {
        perror("asked: mprotect");
        _exit(1);
    }
    memcpy((void *)from, code, sizeof code);
    mprotect((void *)start, length, PROT_READ | PROT_EXEC);
}

__attribute__((constructor)) static void set_up(void)
{
    const char *places = getenv("ASKED");
    size_t slide = 0, at[5];
    if (!places) return;
    dl_iterate_phdr(where, &slide);
    if (sscanf(places, "%zx %zx %zx %zx %zx", &at[0], &at[1], &at[2], &at[3], &at[4]) != 5) {
        fprintf(stderr, "asked: %s\n", places);
        _exit(1);
    }
    jump(slide + at[0], (void *)say_number);
    jump(slide + at[1], (void *)say_dice);
    jump(slide + at[2], (void *)say_number_range);
    jump(slide + at[3], (void *)say_number_percent);
    asked_state = (int(*)[2 + 55])(slide + at[4]);
    /* A shell that the server runs loads this too. */
    unsetenv("ASKED");
}
