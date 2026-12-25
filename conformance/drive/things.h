/* Where all things are in a small land, for the commands that move them. telling.c, which has land.h and
 * writes down what happens, hands what neither it nor shops.h nor bank.h knows to things_obey(). It
 * includes recept.c itself, which is left out of the objects of the server then.
 *
 *   handle I WEAR WEIGHT COST
 *                          the ITEM_* of where the item can be worn, with whether it can be taken, what
 *                          it weighs and what it costs. It is nowhere yet
 *   remains I NAME         the item is the corpse of a player with this name, if it looks like one
 *   disk WORKS             all who play have what is theirs, and can be saved, or with 0 nobody can. Who
 *                          is saved has the event "save"
 *   stores                 what lies in each room, what each character carries, what they wear from the
 *                          first slot to the last, and what is in each item, each from the first to the
 *                          last. An item that is new is -1 minus the first of its values: the coins of
 *                          a pile */

static void handle(void)
{
    struct obj_data *obj = what[number()];
    obj->obj_flags.wear_flags = number();
    obj->obj_flags.weight = number();
    obj->obj_flags.cost = number();
}

static void remains(void)
{
    struct obj_data *obj = what[number()];
    obj->char_name = ss_make(text());
}

static void disk(void)
{
    disk_works = number();
    for (int c = 0; c < characters; c++) who[c]->whole = TRUE;
}

static void put_item(struct obj_data *obj, bool first)
{
    int i = item(obj);
    printf(first ? "%d" : ",%d", i >= 0 ? i : -1 - obj->obj_flags.value[0]);
}

static void put_items(struct obj_data *first)
{
    putchar('[');
    for (struct obj_data *obj = first; obj; obj = obj->next_content) put_item(obj, obj == first);
    putchar(']');
}

static void stores(void)
{
    printf("[[");
    for (int r = 0; r < rooms; r++) {
        if (r) putchar(',');
        put_items(room_db[first_room + r]->contents);
    }
    printf("],[");
    for (int c = 0; c < characters; c++) {
        if (c) putchar(',');
        put_items(who[c]->carrying);
    }
    printf("],[");
    for (int c = 0; c < characters; c++) {
        bool first = true;
        printf(c ? ",[" : "[");
        for (int slot = 0; slot < MAX_WEAR; slot++) {
            if (!who[c]->equipment[slot]) continue;
            put_item(who[c]->equipment[slot], first);
            first = false;
        }
        putchar(']');
    }
    printf("],[");
    for (int i = 0; i < items; i++) {
        if (i) putchar(',');
        put_items(what[i]->contains);
    }
    printf("]]\n");
}

/* Whether it was one of these requests. */
static bool things_obey(char *kind)
{
    if (!strcmp(kind, "stores")) {
        stores();
        return true;
    } else if (!strcmp(kind, "handle")) handle();
    else if (!strcmp(kind, "remains")) remains();
    else if (!strcmp(kind, "disk")) disk();
    else return false;
    puts("done");
    return true;
}
