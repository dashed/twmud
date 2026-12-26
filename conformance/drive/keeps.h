/* The keeps of the clans in a small land. telling.c, which has land.h and spec_rooms.c, hands what nobody else knows to
 * keeps_obey().
 *
 *   keep WHICH C COMMAND TEXT   C types the command with this number and TEXT after it at the altar (0), in
 *                               the shop that gives a thing other words (1), where the forger is (2), or in
 *                               the shop with copies of what a clan keeps (3): what happens. `served` says
 *                               whether it was taken
 *   lies KIND                   one more thing of this kind lies in the room of the first character
 *   of_forge                    [for each character [coins in hand, [for each thing that they carry [its
 *                               kind, the words that mean it, its name, cost, rent, weight, level, flags,
 *                               encumbrance, [its four values], [its five effects]]]], the kinds of what
 *                               lies in the room of the first one]
 *   of_keep                     [for each character [alignment, coins in hand, in the bank, experience],
 *                               for each thing [the words that mean it, its name, how it lies there]] */

static void of_keep(void)
{
    printf("[[");
    for (int c = 0; c < characters; c++)
        printf("%s[%d,%d,%d,%lld]", c ? "," : "", GET_ALIGNMENT(who[c]), GET_GOLD(who[c]),
               GET_BANK(who[c]), GET_EXP(who[c]));
    printf("],[");
    for (int n = 0; n < items; n++) {
        printf(n ? ",[" : "[");
        put_text(ss_data(what[n]->name));
        putchar(',');
        put_text(ss_data(what[n]->short_description));
        putchar(',');
        put_text(ss_data(what[n]->description));
        putchar(']');
    }
    printf("]]\n");
}

/* The number of its kind, or -1. */
static int number_of_kind(const struct obj_data *obj)
{
    return obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt;
}

static void forged_thing(const struct obj_data *obj)
{
    const struct obj_flag_data *is = &obj->obj_flags;

    printf("[%d,", number_of_kind(obj));
    put_text(ss_data(obj->name));
    putchar(',');
    put_text(ss_data(obj->short_description));
    printf(",%d,%d,%d,%ld,%lu,%ld,[", is->cost, is->cost_per_day, is->weight, (long)is->level,
           is->extra_flags, (long)is->encumbrance);
    for (int v = 0; v < 4; v++) printf(v ? ",%d" : "%d", is->value[v]);
    printf("],[");
    for (int n = 0; n < MAX_OBJ_AFFECT; n++)
        printf(n ? ",[%d,%ld]" : "[%d,%ld]", obj->affected[n].location,
               (long)obj->affected[n].modifier);
    printf("]]");
}

static void of_forge(void)
{
    printf("[[");
    for (int c = 0; c < characters; c++) {
        printf(c ? ",[%d,[" : "[%d,[", GET_GOLD(who[c]));
        for (struct obj_data *obj = who[c]->carrying; obj; obj = obj->next_content) {
            if (obj != who[c]->carrying) putchar(',');
            forged_thing(obj);
        }
        printf("]]");
    }
    printf("],[");
    struct obj_data *first = real_roomp(who[0]->in_room)->contents;
    for (struct obj_data *obj = first; obj; obj = obj->next_content)
        printf(obj == first ? "%d" : ",%d", number_of_kind(obj));
    printf("]]\n");
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool keeps_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "keep")) {
        int which = number();
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        spec_proc_func keeps[] = { clan_altar, clan_restring_shop, clan_forger, clan_donation_shop };
        /* Whoever waits for an answer reads that the program has ended, if the server does not come to one. */
        alarm(20);
        served = keeps[which](0, ch, command, argument, SPEC_CMD) != 0;
        alarm(0);
        tell();
    } else if (!strcmp(kind, "of_keep")) of_keep();
    else if (!strcmp(kind, "of_forge")) of_forge();
    else if (!strcmp(kind, "lies")) {
        obj_to_room(make_object(number(), VIRTUAL | NORAND), who[0]->in_room);
        puts("done");
    }
    else return false;
    return true;
}
