/* Calls made by the test copy in observe.patch. No command handler or
 * answer of the server is replaced. */
#include "config.h"
#include <stdio.h>
#include <stdlib.h>
#include "structs.h"
#include "cmdtab.h"

extern "C" int recording_entries(void);
extern "C" void draws_between(int from, int to);
extern "C" void draws_anything(void);
extern "C" void drew_second(int value, int from, int to);

int observed_number(int, int);
int observed_dice(int, int);
int observed_range(int, int);
int observed_percent(void);

int number(int from, int to)
{
    draws_between(from, to);
    int result = observed_number(from, to);
    draws_anything();
    return result;
}

int dice(int count, int size)
{
    draws_between(1, size);
    int result = observed_dice(count, size);
    draws_anything();
    return result;
}

int number_range(int from, int to)
{
    int result = observed_range(from, to);
    if (from < to) drew_second(result, from, to);
    return result;
}

int number_percent(void)
{
    int result = observed_percent();
    drew_second(result, 1, 100);
    return result;
}

/* The spelling is that of this entry. Different entries can have the
 * same handler or the same index. A program's command has its own file. */
void observed_entry(char_data *ch, const command_info *cmd)
{
    if (!recording_entries()) return;
    const char *path;
    if (ch->desc) path = getenv("INVENTORY_HANDLED");
    else if ((ch->specials.mob_act & (ACT_ISNPC | ACT_POLYSELF)) == ACT_ISNPC)
        path = getenv("INVENTORY_MONSTERS");
    else return;
    if (!path) abort();
    FILE *out = fopen(path, "a");
    if (!out || fprintf(out, "%s\n", cmd->name) < 0 || fclose(out)) abort();
}

static bool typed;
static int looking;

void observing_line(const char *line)
{
    typed = line != NULL;
    fprintf(stderr, "types: %s\n", typed ? line : "");
}

/* A search in the room can fail and the outer search still find the
 * character elsewhere. A failed get_char_room is only the first try. */
static char_data *outer(const char *name, char_data *who, bool first = false)
{
    if (!--looking) {
        if (!who && !first) fprintf(stderr, "finds nobody: %s\n", name);
        if (who && typed) fprintf(stderr, "finds: %s\n", name);
    }
    return who;
}

char_data *observed_get_char_room_vis(char_data *, char *);
char_data *observed_get_char_vis_world(char_data *, char *, int *);
char_data *observed_get_char_vis(char_data *, char *);
char_data *observed_get_char_linear(char_data *, const char *, int *, int *);
char_data *observed_get_char(char *);
char_data *observed_get_char_room(char *, int);

char_data *get_char_room_vis(char_data *ch, char *name)
{
    looking++;
    return outer(name, observed_get_char_room_vis(ch, name));
}

char_data *get_char_vis_world(char_data *ch, char *name, int *count)
{
    looking++;
    return outer(name, observed_get_char_vis_world(ch, name, count));
}

char_data *get_char_vis(char_data *ch, char *name)
{
    looking++;
    return outer(name, observed_get_char_vis(ch, name));
}

char_data *get_char_linear(char_data *ch, const char *name, int *range, int *way)
{
    looking++;
    return outer(name, observed_get_char_linear(ch, name, range, way));
}

char_data *get_char(char *name)
{
    looking++;
    return outer(name, observed_get_char(name));
}

char_data *get_char_room(char *name, int room)
{
    looking++;
    return outer(name, observed_get_char_room(name, room), true);
}
