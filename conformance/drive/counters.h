/* The rooms in a small land where the room itself deals with whoever comes. telling.c, which has land.h
 * and writes down what happens, hands what the files before this one do not know to counters_obey().
 *
 *   visits ROOM C COMMAND TEXT
 *                          C types the command with this number and TEXT after it, and ROOM, which is
 *                          "pawnshop", "morgue" or "dump", is where they are: what happens. The morgue
 *                          has its corpses in the next room. "repair N" asks mender N.
 *   dealt                  whether the room took the last one: 0 or 1
 *   prices                 the last of the four values of each item */

static int dealt;

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool counters_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "visits")) {
        char *room = word();
        struct char_data *owner = !strcmp(room, "repair") ? who[number()] : 0;
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        spec_proc_func deals = pawnshop;
        if (!strcmp(room, "morgue")) deals = morgue_shops;
        if (!strcmp(room, "dump")) deals = dump;
        if (owner) deals = RepairGuy;
        dealt = deals(owner, ch, command, argument, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "dealt")) printf("%d\n", dealt);
    else if (!strcmp(kind, "prices")) {
        putchar('[');
        for (int i = 0; i < items; i++)
            printf(i ? ",%d" : "%d", what[i]->obj_flags.value[3]);
        puts("]");
    } else return false;
    return true;
}
