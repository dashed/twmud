/* Where all things are in a small land, for the commands that move them. telling.c, which has land.h and
 * writes down what happens, hands what neither it nor shops.h nor bank.h knows to things_obey(). It
 * includes recept.c itself, which is left out of the objects of the server then.
 *
 *   handle I WEAR WEIGHT COST
 *                          the ITEM_* of where the item can be worn, with whether it can be taken, what
 *                          it weighs and what it costs. It is nowhere yet
 *   remains I NAME         the item is the corpse of a player with this name, if it looks like one
 *   cup I WEIGHT           the item is of a kind of its own, of containers for drinks that weigh this much
 *                          with nothing in them. It has its values, and is nowhere yet
 *   disk WORKS             all who play have what is theirs, and can be saved, or with 0 nobody can. Who
 *                          is saved has the event "save"
 *   fountain C COMMAND TEXT
 *                          C types the command with this number and TEXT after it where a fountain is
 *   alms LEVEL GOLD        this is what a god has set for whoever begs at a fountain
 *   chaos IS               a night of chaos begins, or is over with 0
 *   lent C                 what the character carries, from the first to the last: its name, how many hours it
 *                          has, and whether its timer is that of what the gods lend
 *   learned C              prints the experience of the character
 *   meals                  for each item its words, its four values and what it weighs, or null when it is
 *                          gone, and for each character how drunk, full and quenched they are, and what
 *                          they are under: the spell, the hours, what it changes, by how much and its flags
 *   quiet                  from now on the spells in EATEN do nothing, and only tell that they go off, each
 *                          with an event "spell": its level, its SPELL_TYPE_* and its number
 *   loots C WHAT I         the character takes this out of the item, which is what is left of whom they have
 *                          killed (get_out_of), and what happens is told
 *   stores                 what lies in each room, what each character carries, what they wear from the
 *                          first slot to the last, and what is in each item, each from the first to the
 *                          last. An item that is new is -1 minus the first of its values: the coins of
 *                          a pile */

template <int SPELL>
static void told_spell(ubyte level, struct char_data *ch, char *, int type, struct char_data *victim,
                       struct obj_data *)
{
    if (victim != ch) abort();
    char text[40];
    snprintf(text, sizeof text, "%d %d %d", level, type, SPELL);
    new_event("spell", text)->who = ch;
}

#define EATEN(tell) tell(3) tell(16) tell(28)

static void quiet(void)
{
#define TELL(spell) spell_list[spell].spell_pointer = told_spell<spell>;
    EATEN(TELL)
#undef TELL
}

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

static void cup(void)
{
    int n = number();
    struct index_data *is = &obj_index[MOST - n];
    if (!is->proto) is->proto = calloc(1, sizeof(struct obj_data));
    struct obj_data *kind = (struct obj_data *)is->proto;
    kind->obj_flags.type_flag = ITEM_DRINKCON;
    kind->obj_flags.weight = number();
    kind->obj_flags.value[1] = 0;
    what[n]->item_number = MOST - n;
    /* As one is made, which weighs what its kind does and is nowhere. */
    what[n]->obj_flags.weight = kind->obj_flags.weight;
    weigh_drinkcon(what[n]);
}

static void alms(void)
{
    FOUNTAIN_LEVEL = number();
    FOUNTAIN_GOLD = number();
}

int reimb_timer(object_event *event, long now);

static void lent(void)
{
    struct char_data *ch = who[number()];
    putchar('[');
    for (const struct obj_data *obj = ch->carrying; obj; obj = obj->next_content) {
        const event_t *timer = obj->corpse_timer;
        bool fades = timer && timer->proc == (event_func)reimb_timer;
        printf(obj == ch->carrying ? "[" : ",[");
        put_text(ss_data(obj->short_description));
        printf(",%d,%s]", obj->obj_flags.timer, fades ? "true" : "false");
    }
    puts("]");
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

static void meals(void)
{
    printf("[[");
    for (int i = 0; i < items; i++) {
        const struct obj_data *obj = what[i];
        if (i) putchar(',');
        if (obj->gone) {
            printf("null");
            continue;
        }
        putchar('[');
        put_text(OBJ_NAME(obj));
        printf(",[%d,%d,%d,%d],%d]", obj->obj_flags.value[0], obj->obj_flags.value[1],
               obj->obj_flags.value[2], obj->obj_flags.value[3], obj->obj_flags.weight);
    }
    printf("],[");
    for (int c = 0; c < characters; c++) {
        printf("%s[[%d,%d,%d],[", c ? "," : "", GET_COND(who[c], DRUNK), GET_COND(who[c], FULL),
               GET_COND(who[c], THIRST));
        for (const struct affected_type *af = who[c]->affected; af; af = af->next)
            printf("%s[%d,%d,%d,%ld,%ld]", af == who[c]->affected ? "" : ",", af->type, af->duration,
                   af->location, (long)af->modifier, (long)af->bitvector);
        printf("]]");
    }
    printf("]]\n");
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool things_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "stores")) {
        stores();
        return true;
    } else if (!strcmp(kind, "meals")) {
        meals();
        return true;
    } else if (!strcmp(kind, "lent")) {
        lent();
        return true;
    } else if (!strcmp(kind, "learned")) {
        printf("%lld\n", (long long)GET_EXP(who[number()]));
        return true;
    } else if (!strcmp(kind, "fountain")) {
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        served = Fountain(0, ch, command, argument, SPEC_CMD) != 0;
        tell();
        return true;
    } else if (!strcmp(kind, "loots")) {
        struct char_data *ch = who[number()];
        char *wanted = text();
        get_out_of(ch, wanted, what[number()]);
        tell();
        return true;
    } else if (!strcmp(kind, "handle")) handle();
    else if (!strcmp(kind, "remains")) remains();
    else if (!strcmp(kind, "cup")) cup();
    else if (!strcmp(kind, "disk")) disk();
    else if (!strcmp(kind, "alms")) alms();
    else if (!strcmp(kind, "chaos")) CHAOS = number();
    else if (!strcmp(kind, "quiet")) quiet();
    else return false;
    puts("done");
    return true;
}
