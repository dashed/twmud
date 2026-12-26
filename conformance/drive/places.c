/* Who and what is where, as the C++ server has it: this program is linked with the server's own
 * objects (compile::driver) and moves nobody and nothing itself. It has rooms, characters and
 * items that it makes on request, and calls what the server's commands call: char_to_room,
 * obj_from_obj, extract_char and so on.
 *
 * Its input is a request on each line, with numbers. Rooms count from 0, characters and items in
 * the order in which they came; no number is given twice.
 *
 *   new FLAGS...            start again with so many rooms. 1: ROOM_DARK, 2: it is night there.
 *                           Every second one is in the same zone
 *   character KIND ROOM     KIND 0 is a player, 1 a monster. ROOM -1 is none
 *   item WEIGHT TYPE V2 PLACE [ON BY]...   its value[2] says how long a light burns; its effects.
 *                           PLACE is that of a put: room N, carried N, inside N or worn N SLOT
 *   flags C BITS            AFF_FLAGS, as a spell or the file of monsters sets them
 *   go C ROOM               char_from_room, if they are in one, and char_to_room; -1: only the first
 *   put I room|carried|inside N      out of where it is, by the function for that, and in there
 *   put I worn N SLOT       with equip_char
 *   weigh I BY              weight_change_object
 *   used I                  extract_obj
 *   dissolve I              ObjFromCorpse: what is in it stays where it was
 *   drop C ROOM             StuffToRoom
 *   dies C                  make_corpse and extract_char, for a monster; its corpse is an item
 *   names C RACE PRESENT    one synthetic monster and its corpse. Report the names, owner,
 *                           kind, contents, presence and reference counts after the pulse instead.
 *   gone C                  extract_char
 *   follow C LEADER         add_follower
 *   stop C                  stop_follower
 *   mount C MOUNT           what do_mount does when it works
 *   dismount C              Dismount, and they stand
 *   falls C                 Dismount, and they sit
 *   down C                  they sit where they are, as do_sit, a spell or a fight has it
 *   up C                    gets_up
 *   out                     some go together from now on: a Together begins
 *   come                    all have come: it ends
 *   god C                   they may have more gold than a mortal, and their bank holds 360,000,000
 *   astral C ROOM           spell_astral_group, which leads to this room and has ten seconds
 *   gold C BY               do_mpgold, as the program of a monster gives gold; or somebody drops
 *                           so much, and extract_obj, as when a god purges the room
 *   gives C D N             do_give, N coins; D may be C
 *   drops C N               do_drop; the pile is an item
 *   gets C I                do_get, a pile that lies in the room
 *   banks C BY              bank: put into it, or taken out of it if BY is below 0
 *   splits C N              do_split, among those of their group who are in the room
 *
 * Those who do these things see each other, however dark it is.
 *
 * It answers each with all there is, as JSON on a line: every pointer from both of its ends, and
 * every number that the server keeps besides. It checks none of it, and nothing that a request asks
 * for: whether it makes sense is up to whoever asks, as it is up to the callers in the server. */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "handler.h"
#include "race.h"
#include "spells.h"
#include "spell_util.h"
#include "utility.h"

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern struct zone_data *zone_table;
extern array_t character_list, object_list;
extern FILE *obj_f;
int UpdateMaxLevel(struct char_data *ch);
void assign_max_race_attributes(void);
struct obj_data *create_object(void);
void ObjFromCorpse(struct obj_data *c);
void StuffToRoom(struct char_data *ch, room_num in_room);
struct obj_data *make_corpse(struct char_data *ch);
void weight_change_object(struct obj_data *obj, int weight);
int is_empty(int zone);
void spell_astral_group(ubyte level, struct char_data *ch, int type, struct char_data *victim,
                        struct obj_data *obj);
void do_mpgold(struct char_data *ch, char *arg, int cmd);
int bank(void *me, struct char_data *ch, int cmd, char *arg, int type);

enum { MOST = 4096, FIRST_ROOM = 3001 };

static int rooms, characters, items;
static struct char_data *who[MOST];
static struct obj_data *what[MOST];

static long number(void)
{
    char *word = strtok(0, " \n");
    if (!word) {
        fprintf(stderr, "a number is missing\n");
        exit(2);
    }
    return atol(word);
}

/* ---- What there is ---- */

/* The server frees what is gone, so only its lists say who still is there. */
static bool is_in(array_t *list, void *thing)
{
    for (int i = list->first; i < list->last; i++)
        if (thing && list->elements[i] == thing) return true;
    return false;
}

static void forget_the_gone(void)
{
    for (int i = 0; i < characters; i++)
        if (!is_in(&character_list, who[i])) who[i] = 0;
    for (int i = 0; i < items; i++)
        if (!is_in(&object_list, what[i])) what[i] = 0;
}

/* -1 is none. Whoever is gone and still pointed to is -2. */
static int character(struct char_data *ch)
{
    if (!ch) return -1;
    for (int i = 0; i < characters; i++)
        if (who[i] == ch) return i;
    return -2;
}

static int item(struct obj_data *obj)
{
    if (!obj) return -1;
    for (int i = 0; i < items; i++)
        if (what[i] == obj) return i;
    return -2;
}

static long room(room_num number) { return number == NOWHERE ? -1 : number - FIRST_ROOM; }

static void list_items(const char *name, struct obj_data *first)
{
    int length = 0;
    printf(",\"%s\":[", name);
    for (; first && length < MOST; first = first->next_content) {
        int n = item(first);
        printf(length++ ? ",%d" : "%d", n);
        if (n == -2) break; /* and what comes after is not to be read */
    }
    putchar(']');
}

/* Every player who is somewhere has a connection while the server is asked whether a zone is
 * empty, and only then: nothing is to be sent there. */
static void connect_players(void)
{
    static struct descriptor_data *playing[MOST];

    list_init(&descriptor_list, 0);
    for (int c = 0; c < characters; c++) {
        if (!who[c] || IS_NPC(who[c]) || who[c]->in_room == NOWHERE) continue;
        if (!playing[c]) CREATE(playing[c], struct descriptor_data, 1);
        playing[c]->character = who[c];
        list_push(&descriptor_list, &playing[c]->link);
    }
}

static void everything(void)
{
    int length;

    connect_players();

    printf("{\"rooms\":[");
    for (int r = 0; r < rooms; r++) {
        struct room_data *rp = room_db[FIRST_ROOM + r];
        printf(r ? ",{\"people\":[" : "{\"people\":[");
        length = 0;
        for (struct char_data *ch = rp->people; ch && length < MOST; ch = ch->next_in_room) {
            int n = character(ch);
            printf(length++ ? ",%d" : "%d", n);
            if (n == -2) break;
        }
        putchar(']');
        list_items("items", rp->contents);
        /* what the macros say that most of the server asks */
        printf(",\"dark\":%s,\"bright\":%s", IS_DARK(rp) ? "true" : "false",
               IS_LIGHT(rp) ? "true" : "false");
        printf(",\"empty\":%s}", is_empty(rp->zone) ? "true" : "false");
    }
    list_init(&descriptor_list, 0);
    printf("],\"characters\":{");
    length = 0;
    for (int c = 0; c < characters; c++) {
        struct char_data *ch = who[c];
        int worn = 0;
        if (!ch) continue;
        printf(length++ ? ",\"%d\":{" : "\"%d\":{", c);
        printf("\"room\":%ld", room(ch->in_room));
        list_items("carried", ch->carrying);
        printf(",\"worn\":[");
        for (int slot = 0; slot < MAX_WEAR; slot++)
            if (ch->equipment[slot])
                printf(worn++ ? ",[%d,%d]" : "[%d,%d]", slot, item(ch->equipment[slot]));
        printf("],\"weight\":%d,\"count\":%d,\"leader\":%d,\"followers\":[", IS_CARRYING_W(ch),
               IS_CARRYING_N(ch), character(ch->master));
        worn = 0;
        for (struct follow_type *f = ch->followers; f; f = f->next)
            printf(worn++ ? ",%d" : "%d", character(f->follower));
        printf("],\"mount\":%d,\"rider\":%d,\"flags\":%lu,\"armor\":%d,\"hitroll\":%d,"
               "\"position\":%d,\"in_hand\":%d,\"in_bank\":%d}", character(MOUNTED(ch)),
               character(RIDDEN(ch)), AFF_FLAGS(ch), GET_AC(ch), GET_HITROLL(ch), GET_POS(ch),
               GET_GOLD(ch), GET_BANK(ch));
    }
    printf("},\"items\":{");
    length = 0;
    for (int i = 0; i < items; i++) {
        struct obj_data *obj = what[i];
        if (!obj) continue;
        printf(length++ ? ",\"%d\":{" : "\"%d\":{", i);
        printf("\"room\":%ld,\"carried_by\":%d,\"worn_by\":%d,\"slot\":%d,\"inside\":%d",
               room(obj->in_room), character(obj->carried_by), character(obj->equipped_by),
               obj->eq_pos, item(obj->in_obj));
        list_items("items", obj->contains);
        printf(",\"around\":%ld,\"own_weight\":%d,\"weight\":%d,\"effects\":[",
               room(room_of_object(obj)), obj->obj_flags.weight, GET_OBJ_WEIGHT(obj));
        for (int j = 0; j < MAX_OBJ_AFFECT; j++)
            printf(j ? ",[%d,%ld]" : "[%d,%ld]", obj->affected[j].location,
                   (long)obj->affected[j].modifier);
        printf("],\"coins\":%d}",
               obj->obj_flags.type_flag == ITEM_MONEY ? obj->obj_flags.value[0] : -1);
    }
    printf("}}\n");
}

/* ---- The requests ---- */

static void begin_again(void)
{
    /* Nothing of the last time is given back: the server's own lists may be what is broken. */
    character_list.first = character_list.last = 0;
    object_list.first = object_list.last = 0;
    rooms = characters = items = 0;
    for (char *word; (word = strtok(0, " \n")); rooms++) {
        struct room_data *rp = room_db[FIRST_ROOM + rooms];
        if (!rp) {
            CREATE(rp, struct room_data, 1);
            room_db[FIRST_ROOM + rooms] = rp;
        }
        memset(rp, 0, sizeof *rp);
        rp->number = FIRST_ROOM + rooms;
        rp->zone = rooms % 2;
        rp->name = strdup("A room");
        rp->room_flags = atol(word) & 1 ? DARK : 0;
        rp->dark = (atol(word) & 2) != 0;
    }
    top_of_world = FIRST_ROOM + rooms;
}

static void new_character(void)
{
    struct char_data *ch;
    long kind = number(), where = number();

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ss_make("somebody");
    ch->player.short_descr = ss_make("somebody");
    ch->nr = kind ? 1 : -1;
    if (kind) ch->specials.mob_act = ACT_ISNPC;
    if (kind) mob_index[1].number++;
    GET_LEVEL(ch, WARRIOR_LEVEL_IND) = 1; /* the bank asks */
    UpdateMaxLevel(ch);
    ch->abilities.str = ch->abilities.dex = 12;
    GET_RACE(ch) = RACE_HUMAN;
    GET_HIT(ch) = ch->points.max_hit = 100;
    ch->specials.damnodice = ch->specials.damsizedice = 1;
    array_insert(&character_list, ch);
    who[characters++] = ch;
    if (where >= 0) char_to_room(ch, FIRST_ROOM + where);
}

struct place {
    char *kind;
    long number, slot;
};

static struct place place(void)
{
    struct place place = { strtok(0, " \n") };
    place.number = number();
    if (!strcmp(place.kind, "worn")) place.slot = number();
    return place;
}

static void to(struct obj_data *obj, struct place place)
{
    if (!strcmp(place.kind, "room")) obj_to_room(obj, FIRST_ROOM + place.number);
    else if (!strcmp(place.kind, "carried")) obj_to_char(obj, who[place.number]);
    else if (!strcmp(place.kind, "inside")) obj_to_obj(obj, what[place.number]);
    else if (!strcmp(place.kind, "worn")) equip_char(who[place.number], obj, place.slot);
    else {
        fprintf(stderr, "no such place: %s\n", place.kind);
        exit(2);
    }
}

static void new_item(void)
{
    struct obj_data *obj = create_object();
    struct place at;
    char *word;

    /* what parse_object makes of the numbers of a file */
    obj->item_number = -1;
    obj->in_room = NOWHERE;
    obj->eq_pos = -1;
    obj->name = ss_make("thing");
    obj->short_description = ss_make("a thing");
    obj->description = ss_make("A thing is here.");
    obj->obj_flags.weight = number();
    obj->obj_flags.type_flag = number();
    obj->obj_flags.value[2] = number();
    at = place();
    for (int j = 0; j < MAX_OBJ_AFFECT && (word = strtok(0, " \n")); j++) {
        obj->affected[j].location = atol(word);
        obj->affected[j].modifier = number();
    }
    array_insert(&object_list, obj); /* as make_object does */
    what[items++] = obj;
    to(obj, at);
}

/* The way out of each place that the commands take: get, drop, remove, get from a bag. */
static void take_out(struct obj_data *obj)
{
    if (obj->in_room != NOWHERE) obj_from_room(obj);
    else if (obj->carried_by) obj_from_char(obj);
    else if (obj->equipped_by) unequip_char(obj->equipped_by, obj->eq_pos);
    else if (obj->in_obj) obj_from_obj(obj);
}

static void put(void)
{
    struct obj_data *obj = what[number()];
    struct place at = place();

    take_out(obj);
    to(obj, at);
}

/* Whatever place on the astral plane the spell draws, it is this room. SIGALRM ends a loop that does
 * not end. */
static void astral(struct char_data *ch, int room)
{
    static const int plane[] = {7601, 7618, 7633, 7650};
    enum { PLACES = sizeof plane / sizeof *plane };

    for (int i = 0; i < PLACES; i++) room_db[plane[i]] = room_db[room];
    top_of_world = plane[PLACES - 1];
    alarm(10);
    spell_astral_group(50, ch, SPELL_TYPE_SPELL, 0, 0);
    alarm(0);
    for (int i = 0; i < PLACES; i++) {
        room_db[plane[i]] = 0;
        for (int c = 0; c < characters; c++)
            if (who[c] && who[c]->in_room == plane[i]) who[c]->in_room = room;
    }
    top_of_world = FIRST_ROOM + rooms;
}

static void dies(struct char_data *ch)
{
    struct room_data *rp = real_roomp(ch->in_room);

    make_corpse(ch);
    what[items++] = rp->contents;
    for (struct obj_data *obj = rp->contents->contains; obj; obj = obj->next_content)
        if (item(obj) == -2) what[items++] = obj; /* the gold */
    extract_char(ch);
}

/* A command that somebody gives, about `about` if it is not 0. The commands find each other by name,
 * and only whom one sees. */
static void commands(struct char_data *ch, void (*command)(struct char_data *, char *, int),
                     struct char_data *about, const char *format, long n)
{
    struct room_data *rp = real_roomp(ch->in_room), was = *rp;
    char line[80], name[] = "payee";
    sstring_t *own = about ? about->player.name : 0;

    REMOVE_BIT(rp->room_flags, DARK);
    rp->dark = 0;
    if (about) about->player.name = ss_make(name);
    snprintf(line, sizeof line, format, n, name);
    command(ch, line, 0);
    if (about) about->player.name = own;
    rp->room_flags = was.room_flags;
    rp->dark = was.dark;
}

static void lose(struct char_data *ch, long coins)
{
    long had = GET_GOLD(ch);

    commands(ch, do_drop, 0, " %ld coins", coins);
    if (GET_GOLD(ch) < had) extract_obj(real_roomp(ch->in_room)->contents);
}

/* The program is that of a monster that nobody sees, in the same room. */
static void find(struct char_data *ch, long coins)
{
    static struct char_data one;

    clear_char(&one);
    one.specials.mob_act = ACT_ISNPC;
    one.nr = 1;
    one.in_room = ch->in_room;
    commands(&one, do_mpgold, ch, "%2$s %1$ld", coins);
}

/* The one kind of item that has a file: number 21, of which the server makes corpses. */
static void describe_corpses(void)
{
    obj_f = tmpfile();
    fputs("corpse~\na corpse~\nA corpse.~\n~\n15 0 1\n0 0 0 0\n1 1 0\n0 0 0\n$~\n", obj_f);
    obj_index[1].virt = 21;
}

/* The two equal names have different addresses. Looting asks for the second
 * one. The pattern keeps the three original texts alive for counting. */
static void names(struct char_data *ch)
{
    GET_RACE(ch) = number();
    int present = number();
    struct obj_data *pattern = make_object(21, VIRTUAL | NORAND);
    struct obj_data *carried = ch->carrying;
    sstring_t *first = ch->player.name;
    ch->player.name = ss_split(ss_share(first));
    ss_free(ch->player.short_descr);
    ch->player.short_descr = ss_make("a visitor");
    sstring_t *texts[] = {pattern->name, pattern->short_description, pattern->description,
                          first, ch->player.name};
    int before[5];
    for (int i = 0; i < 5; i++) before[i] = texts[i]->ref_count;

    top_of_objt = present;
    struct obj_data *corpse = make_corpse(ch);
    top_of_objt = 1;
    printf("[\"%s\",\"%s\",\"%s\",%d,%d,%d,%d", OBJ_NAME(corpse), OBJ_SHORT(corpse),
           OBJ_DESC(corpse), !corpse->char_name ? 0 : corpse->char_name == ch->player.name ? 1 : -1,
           corpse->item_number, carried && carried->in_obj == corpse,
           is_in(&object_list, corpse));
    extract_obj(corpse);
    free_the_gone();
    for (int i = 0; i < 5; i++) printf(",%d", (int)texts[i]->ref_count - before[i]);
    puts("]");
    ss_free(first);
    extract_obj(pattern);
    extract_char(ch);
    free_the_gone();
}

static Together *journey;

static bool obey(char *kind)
{
    if (!strcmp(kind, "new")) begin_again();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "item")) new_item();
    else if (!strcmp(kind, "put")) put();
    else if (!strcmp(kind, "flags")) {
        struct char_data *ch = who[number()];
        AFF_FLAGS(ch) = number();
    } else if (!strcmp(kind, "god")) {
        struct char_data *ch = who[number()];
        ch->player.trust = TRUST_IMP;
        GET_LEVEL(ch, WARRIOR_LEVEL_IND) = 200;
        UpdateMaxLevel(ch);
    } else if (!strcmp(kind, "go")) {
        struct char_data *ch = who[number()];
        long where = number();
        if (ch->in_room != NOWHERE) char_from_room(ch);
        if (where >= 0) char_to_room(ch, FIRST_ROOM + where);
    } else if (!strcmp(kind, "weigh")) {
        struct obj_data *obj = what[number()];
        weight_change_object(obj, number());
    } else if (!strcmp(kind, "used")) extract_obj(what[number()]);
    else if (!strcmp(kind, "dissolve")) ObjFromCorpse(what[number()]);
    else if (!strcmp(kind, "drop")) {
        struct char_data *ch = who[number()];
        StuffToRoom(ch, FIRST_ROOM + number());
    } else if (!strcmp(kind, "dies")) dies(who[number()]);
    else if (!strcmp(kind, "gone")) extract_char(who[number()]);
    else if (!strcmp(kind, "follow")) {
        struct char_data *ch = who[number()];
        add_follower(ch, who[number()], 0);
    } else if (!strcmp(kind, "stop")) stop_follower(who[number()]);
    else if (!strcmp(kind, "mount")) {
        struct char_data *ch = who[number()], *mount = who[number()];
        MOUNTED(ch) = mount;
        RIDDEN(mount) = ch;
        GET_POS(ch) = POSITION_MOUNTED;
    } else if (!strcmp(kind, "dismount")) {
        struct char_data *ch = who[number()];
        Dismount(ch, MOUNTED(ch), POSITION_STANDING);
    } else if (!strcmp(kind, "falls")) {
        struct char_data *ch = who[number()];
        Dismount(ch, MOUNTED(ch), POSITION_SITTING);
    } else if (!strcmp(kind, "down")) GET_POS(who[number()]) = POSITION_SITTING;
    else if (!strcmp(kind, "up")) gets_up(who[number()]);
    else if (!strcmp(kind, "out")) journey = new Together;
    else if (!strcmp(kind, "come")) {
        delete journey;
        journey = 0;
    } else if (!strcmp(kind, "astral")) {
        struct char_data *ch = who[number()];
        astral(ch, FIRST_ROOM + number());
    } else if (!strcmp(kind, "gold")) {
        struct char_data *ch = who[number()];
        long by = number();
        by < 0 ? lose(ch, -by) : find(ch, by);
    } else if (!strcmp(kind, "gives")) {
        struct char_data *ch = who[number()], *to = who[number()];
        commands(ch, do_give, to, " %ld coins %s", number());
    } else if (!strcmp(kind, "drops")) {
        struct char_data *ch = who[number()];
        commands(ch, do_drop, 0, " %ld coins", number());
        what[items++] = real_roomp(ch->in_room)->contents;
    } else if (!strcmp(kind, "gets")) {
        struct char_data *ch = who[number()];
        struct obj_data *pile = what[number()];
        sstring_t *own = pile->name;
        pile->name = ss_make("payment");
        commands(ch, do_get, 0, " payment", 0);
        if (is_in(&object_list, pile)) pile->name = own;
    } else if (!strcmp(kind, "banks")) {
        struct char_data *ch = who[number()];
        long by = number();
        char line[40];
        snprintf(line, sizeof line, " %ld", labs(by));
        bank(0, ch, by < 0 ? 220 : 219, line, 0);
    } else if (!strcmp(kind, "splits")) {
        struct char_data *ch = who[number()];
        commands(ch, do_split, 0, " %ld", number());
    } else return false;
    return true;
}

int main(void)
{
    char *request = 0;
    size_t size = 0;

    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    CREATE(mob_index, struct index_data, 2);
    CREATE(obj_index, struct index_data, 2);
    describe_corpses();
    assign_max_race_attributes();   /* do_get asks how much somebody can carry */
    event_init();
    top_of_mobt = top_of_objt = 1;
    CREATE(zone_table, struct zone_data, 2);

    while (getline(&request, &size, stdin) > 0) {
        char *kind = strtok(request, " \n");
        if (kind && !strcmp(kind, "names")) {
            names(who[number()]);
            fflush(stdout);
            continue;
        }
        if (!kind || !obey(kind)) {
            fprintf(stderr, "no such request: %s\n", kind ? kind : "");
            return 2;
        }
        if (characters == MOST || items == MOST) return 3;
        forget_the_gone();
        everything();
        fflush(stdout);
    }
    return 0;
}
