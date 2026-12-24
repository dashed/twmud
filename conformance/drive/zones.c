/* What a reset of a zone does in the C++ server: this program is linked with the server's own
 * objects (compile::driver), and has nothing in it that carries out a command of a zone or decides
 * when a zone is due. It reads a request from each line, and answers with some lines and an empty
 * one.
 *
 *   seed N                  the random numbers follow from N, as in drive/world.c
 *   script N...             the next answers of random(), and 0 after them
 *   property KIND LEVEL LENGTH EFFECTS
 *                           an item of this kind and level gets a random property (add_random_obj).
 *                           Its name has so many letters, and so many effects are taken
 */

#define main server_main
#include "main.c"
#undef main

#include <stdint.h>

#include "db.random.h"
#include "handler.h"

#ifndef __THROW
#define __THROW
#endif

/* ---- What the server asks the C library, and a request decides here ---- */

static uint64_t seed;
static long drawn; /* how often random() was asked */
static long script[64];
static int scripted, script_at;

/* SplitMix64, as conformance/src/world.rs has it too, or what the script says. */
long random(void) __THROW
{
    uint64_t z;

    drawn++;
    if (scripted) return script_at < scripted ? script[script_at++] : 0;
    z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return (long)((z ^ (z >> 31)) >> 33);
}

/* init_mm (xrand.c) starts the other generator from the clock. */
int gettimeofday(struct timeval *now, void *) __THROW
{
    now->tv_sec = (time_t)(seed & 0x3fffffff);
    now->tv_usec = 0;
    return 0;
}

static long argument(void)
{
    char *word = strtok(0, " \n");

    if (!word) {
        fprintf(stderr, "a number is missing\n");
        exit(2);
    }
    return atol(word);
}

/* ---- Printing ---- */

static void print_item(struct obj_data *obj)
{
    int i;

    printf("item %d|%s|%s|%lu|", obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt,
           ss_data(obj->short_description), ss_data(obj->name),
           (unsigned long)GET_OBJ_EXTRA(obj));
    for (i = 0; i < 4; i++)
        printf("%d ", obj->obj_flags.value[i]);
    printf("|%ld|%d|", (long)obj->obj_flags.level, obj->obj_flags.tick);
    for (i = 0; i < MAX_OBJ_AFFECT; i++)
        printf("%d:%ld ", obj->affected[i].location, obj->affected[i].modifier);
    putchar('\n');
}

/* ---- The requests ---- */

static void begin_seed(void)
{
    seed = argument();
    init_mm();
    drawn = scripted = 0;
}

static void begin_script(void)
{
    char *word;

    drawn = scripted = script_at = 0;
    while ((word = strtok(0, " \n")))
        script[scripted++] = atol(word);
}

static void property(void)
{
    struct obj_data *obj = create_object();
    char name[128];
    int i, length, taken;

    obj->item_number = -1;
    obj->obj_flags.type_flag = argument();
    obj->obj_flags.level = argument();
    length = argument();
    taken = argument();
    memset(name, 'x', sizeof name);
    name[length] = 0;
    obj->short_description = ss_make(name);
    obj->name = ss_make("thing");
    for (i = 0; i < taken; i++) {
        obj->affected[i].location = APPLY_CHAR_WEIGHT;
        obj->affected[i].modifier = i;
    }
    add_random_obj(obj);
    print_item(obj);
    printf("drawn %ld\n", drawn);
    free_obj(obj);
}

static bool obey(char *request)
{
    if (!strcmp(request, "seed")) begin_seed();
    else if (!strcmp(request, "script")) begin_script();
    else if (!strcmp(request, "property")) property();
    else return false;
    return true;
}

int main(void)
{
    char *line = 0;
    size_t size = 0;

    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    event_init();
    setup_random_tree();
    while (getline(&line, &size, stdin) > 0) {
        char *request = strtok(line, " \n");

        if (!request || !obey(request)) {
            fprintf(stderr, "no such request: %s\n", request ? request : "");
            return 2;
        }
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
