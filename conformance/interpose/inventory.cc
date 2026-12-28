/* Loaded into the server (interpose.h), and compiled with the patched headers of its own build.
 * It reads the tables that the server really uses, once it has booted: at the first select of
 * its game loop.
 *
 * INVENTORY_SYMBOLS   where things are in the program: " name=address", from nm
 * INVENTORY_TABLES    write the tables to this file, and end the server. src/inventory.rs
 *                     reads it. Handlers are written as addresses, for nm to name.
 * INVENTORY_HANDLED   go on, and write to this file the name of each command whose handler a
 *                     player reaches, once. The table is changed for that: each entry calls
 *                     its handler through a function of its own.
 * INVENTORY_MONSTERS  a separate list of entries reached by monsters without a player. */

#include "config.h"
#include <link.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <unistd.h>

#include "structs.h"
#include "db.h"
#include "cmdtab.h"
#include "varfunc.h"

#undef REAL /* db.h has another */
#include "interpose.h"

static int slide_of(struct dl_phdr_info *program, size_t, void *slide)
{
    *(size_t *)slide = program->dlpi_addr;
    return 1; /* the program comes first */
}

static size_t slide(void)
{
    size_t found = 0;
    dl_iterate_phdr(slide_of, &found);
    return found;
}

/* The function or variable `name` of the server. */
static void *at(const char *name)
{
    char wanted[100];
    snprintf(wanted, sizeof wanted, " %s=", name);
    const char *found = strstr(getenv("INVENTORY_SYMBOLS"), wanted);
    if (!found) {
        fprintf(stderr, "inventory: the server has no %s\n", name);
        _exit(1);
    }
    return (void *)(slide() + strtoul(found + strlen(wanted), 0, 16));
}

template <class T> static T &variable(const char *name) { return *(T *)at(name); }

static unsigned long address(void *function)
{
    return function ? (unsigned long)function - slide() : 0;
}

static struct command_info *commands(void) { return (struct command_info *)at("cmd_list"); }

/* ---- The tables ---- */

static void write_commands(FILE *out)
{
    const char **postures = (const char **)at("position_types");
    struct set_struct *groups = (struct set_struct *)at("gcmd_list");
    struct command_info *(*lookup)(char *, int) =
        (struct command_info * (*)(char *, int)) at("lookup_command");

    for (struct command_info *c = commands(); c->name; c++) {
        const char *posture = postures[(int)c->minimum_position];
        const char *group = c->min_trust ? "?" : "-";
        for (struct set_struct *g = groups; g->cmd; g++)
            if (g->bit == c->min_trust) group = g->cmd;
        fprintf(out, "command\t%s\t%d\t%lx\t%s\t%d\t%s\n", c->name, c->index,
                address((void *)c->command_pointer), posture, c->minimum_level, group);
        for (size_t n = 1; n <= strlen(c->name); n++) {
            char prefix[100];
            snprintf(prefix, sizeof prefix, "%.*s", (int)n, c->name);
            struct command_info *found = lookup(prefix, 0);
            fprintf(out, "prefix\t%s\t%s\n", prefix, found ? found->name : "");
        }
    }
}

/* Each program, with the words that it starts at: its other arguments have names. */
static void write_programs(FILE *out, const char *owner, long number, Function *f)
{
    for (; f; f = f->next) {
        fprintf(out, "program\t%s\t%ld\t%s", owner, number, f->name);
        for (int i = 0; i < f->NumArgs; i++)
            if (f->Arg[i].type == 1 && !*f->Arg[i].name)
                fprintf(out, "\t%s", f->Arg[i].CValue());
        fprintf(out, "\n");
    }
}

static void write_index(FILE *out, const char *owner, struct index_data *index, int count)
{
    char *(*type)(int) = (char *(*)(int)) at("mprog_type_to_name");
    struct char_data *(*make_mobile)(int, int) =
        (struct char_data * (*)(int, int)) at("make_mobile");
    for (int i = 0; i < count; i++) {
        /* The first monster of its kind takes the procedure away if the world file does not
         * say that it has one. Which kinds the boot makes is chance, so make them all. */
        if (index[i].func && !strcmp(owner, "mob")) make_mobile(index[i].virt, VIRTUAL);
        if (index[i].func)
            fprintf(out, "special\t%s\t%d\t%lx\n", owner, index[i].virt,
                    address((void *)index[i].func));
        write_programs(out, owner, index[i].virt, index[i].mobprogs2);
        write_programs(out, owner, index[i].virt, index[i].objprogs2);
        for (MPROG_DATA *old = index[i].mobprogs; old; old = old->next)
            fprintf(out, "program\told %s\t%d\t%s\n", owner, index[i].virt, type(old->type));
    }
}

static void write_tables(FILE *out)
{
    write_commands(out);
    write_index(out, "mob", variable<struct index_data *>("mob_index"),
                variable<int>("top_of_mobt") + 1);
    write_index(out, "object", variable<struct index_data *>("obj_index"),
                variable<int>("top_of_objt") + 1);
    struct room_data *(*room)(room_num) = (struct room_data * (*)(room_num)) at("real_roomp");
    for (room_num number = 0; number < WORLD_SIZE; number++) {
        struct room_data *r = room(number);
        if (!r) continue;
        if (r->funct)
            fprintf(out, "special\troom\t%ld\t%lx\n", (long)number, address((void *)r->funct));
        write_programs(out, "room", number, r->roomprogs2);
    }
    struct zone_data *zones = variable<struct zone_data *>("zone_table");
    for (int z = 0; z <= variable<int>("top_of_zone_table"); z++) {
        write_programs(out, "zone", z, zones[z].zoneprogs2);
        for (struct reset_com *c = zones[z].cmd; c && c->command != 'S'; c++)
            fprintf(out, "reset\t%c\n", c->command);
    }
}

/* ---- Which handlers players reach ---- */

typedef void (*handler)(struct char_data *, char *, int);
enum { MAX_COMMANDS = 700 };
static handler handlers[MAX_COMMANDS];
static bool seen[MAX_COMMANDS], by_monsters[MAX_COMMANDS];

static void note(int n, bool monster)
{
    bool *list = monster ? by_monsters : seen;
    if (list[n]) return;
    list[n] = true;
    const char *path = getenv(monster ? "INVENTORY_MONSTERS" : "INVENTORY_HANDLED");
    if (!path) return;
    if (FILE *out = fopen(path, "a")) {
        fprintf(out, "%s\n", commands()[n].name);
        fclose(out);
    }
}

/* Entry N of the table and those before it. */
template <int N> struct Entry {
    static void handle(struct char_data *ch, char *argument, int index)
    {
        if (ch->desc) note(N, false);
        else if ((ch->specials.mob_act & (ACT_ISNPC | ACT_POLYSELF)) == ACT_ISNPC) note(N, true);
        handlers[N](ch, argument, index);
    }
    static void take_over(int count)
    {
        struct command_info *c = &commands()[N];
        if (N < count && c->command_pointer) {
            handlers[N] = c->command_pointer;
            c->command_pointer = handle;
        }
        Entry<N - 1>::take_over(count);
    }
};
template <> struct Entry<-1> {
    static void take_over(int) {}
};

static void booted(void)
{
    if (const char *path = getenv("INVENTORY_TABLES")) {
        FILE *out = fopen(path, "w");
        write_tables(out);
        fprintf(out, "end\n");
        _exit(fclose(out) ? 1 : 0);
    }
    if (getenv("INVENTORY_HANDLED")) {
        int count = 0;
        while (commands()[count].name) count++;
        if (count > MAX_COMMANDS) {
            fprintf(stderr, "inventory: more than %d commands\n", MAX_COMMANDS);
            _exit(1);
        }
        Entry<MAX_COMMANDS - 1>::take_over(count);
    }
}

extern "C" int inventory_select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout)
{
    static bool done;
    if (!done) {
        done = true;
        booted();
    }
    return REAL(select)(n, r, w, e, timeout);
}

INTERPOSE(inventory_select, select);
