/* A small land that a test lays out in the C++ server: rooms, and who and what is in them. A driver
 * that needs one includes this after main.c, and hands what land_obey() does not know to its own
 * requests. conformance::land has the other end.
 *
 * Each request is a line. Rooms, characters and items count from 0, a text is in hexadecimal, and "-"
 * is an empty one.
 *
 *   new                          start again, with nothing there
 *   room FLAGS NIGHT             NIGHT: neither sun nor moon reaches it
 *   character ROOM NAMES SHORT   a player, standing; ROOM -1 is nowhere. NAMES are the words that
 *                                mean them, and SHORT is what others read
 *   item FLAGS NAMES SHORT       ITEM_*; it is nowhere
 *   gives I ON BY                this, too, up to five times: APPLY_*, and how much or which flags
 *   put I room|carried|inside N  out of nowhere and in there
 *   put I worn N SLOT            the same with equip_char
 *   be C WHAT VALUE              as be() has it */

#include "find.h"
#include "handler.h"
#include "race.h"
#include "spells.h"
#include "util_str.h"
#include "utility.h"

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern array_t character_list, object_list;

enum { MOST = 1024, FIRST_ROOM = 3001 };

static int rooms, characters, items;
static struct char_data *who[MOST];
static struct obj_data *what[MOST];

/* -1 is none, -2 one that the test does not know. */
static int character(const void *ch)
{
    for (int i = 0; i < characters; i++)
        if (ch && who[i] == ch) return i;
    return ch ? -2 : -1;
}

static int item(const void *obj)
{
    for (int i = 0; i < items; i++)
        if (obj && what[i] == obj) return i;
    return obj ? -2 : -1;
}

static void put_text(const char *text)
{
    putchar('"');
    for (; *text; text++) printf("%02x", (unsigned char)*text);
    putchar('"');
}

/* ---- What a request is made of ---- */

static char *word(void)
{
    char *word = strtok(0, " \n");
    if (!word) {
        fprintf(stderr, "a word is missing\n");
        exit(2);
    }
    return word;
}

static long number(void) { return atol(word()); }

/* It is read in the word itself. */
static char *unhex(char *hex)
{
    static const char digits[] = "0123456789abcdef";
    char *out = hex;
    if (*hex == '-') *hex = 0;
    for (char *in = hex; *in; in += 2)
        *out++ = (strchr(digits, in[0]) - digits) * 16 + (strchr(digits, in[1]) - digits);
    *out = 0;
    return hex;
}

static char *text(void) { return unhex(word()); }

/* ---- The requests ---- */

/* What else the driver has to forget for a new land, if anything. */
static void (*land_forget)(void);

static void start_again(void)
{
    if (land_forget) land_forget();
    /* Nothing of the last time is given back. */
    character_list.first = character_list.last = 0;
    object_list.first = object_list.last = 0;
    for (int r = 0; r < rooms; r++) room_db[FIRST_ROOM + r] = 0;
    rooms = characters = items = 0;
}

static void new_room(void)
{
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = FIRST_ROOM + rooms;
    rp->name = strdup("A room");
    rp->room_flags = number();
    rp->dark = number();
    room_db[FIRST_ROOM + rooms++] = rp;
    top_of_world = FIRST_ROOM + rooms;
}

static void new_character(void)
{
    struct char_data *ch;
    long room = number();

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ss_make(text());
    ch->player.short_descr = ss_make(text());
    ch->nr = -1;
    ch->abilities.str = ch->abilities.dex = 12;
    GET_RACE(ch) = RACE_HUMAN;
    GET_HIT(ch) = ch->points.max_hit = 100;
    GET_POS(ch) = POSITION_STANDING;
    array_insert(&character_list, ch);
    who[characters++] = ch;
    if (room >= 0) char_to_room(ch, FIRST_ROOM + room);
}

static void new_item(void)
{
    struct obj_data *obj;
    CREATE(obj, struct obj_data, 1);
    obj->item_number = -1;
    obj->in_room = NOWHERE;
    obj->eq_pos = -1;
    obj->obj_flags.extra_flags = number();
    obj->name = ss_make(text());
    obj->short_description = ss_make(text());
    array_insert(&object_list, obj);
    what[items++] = obj;
}

static void gives(void)
{
    struct obj_affected_type *one = what[number()]->affected;
    while (one->location) one++;
    one->location = number();
    one->modifier = number();
}

static void put(void)
{
    struct obj_data *obj = what[number()];
    char *place = word();
    long n = number();

    if (!strcmp(place, "room")) obj_to_room(obj, FIRST_ROOM + n);
    else if (!strcmp(place, "carried")) obj_to_char(obj, who[n]);
    else if (!strcmp(place, "inside")) obj_to_obj(obj, what[n]);
    else if (!strcmp(place, "worn")) equip_char(who[n], obj, number());
    else {
        fprintf(stderr, "nothing can be put %s\n", place);
        exit(2);
    }
}

static void be(void)
{
    struct char_data *ch = who[number()];
    char *what = word();
    long value = number();

    if (!strcmp(what, "body")) ch->specials.mob_act = value;         /* ACT_* */
    else if (!strcmp(what, "flags")) ch->specials.flags = value;     /* PLR_* */
    else if (!strcmp(what, "affected")) AFF_FLAGS(ch) = value;       /* AFF_* */
    else if (!strcmp(what, "trust")) ch->player.trust = value;
    else if (!strcmp(what, "all_seeing")) ch->player.godinfo.cmdset = value ? GCMD_HIGH : 0;
    else if (!strcmp(what, "invisible")) ch->invis_level = value;
    else if (!strcmp(what, "sees")) ch->specials.see_invis_level = value;
    else if (!strcmp(what, "classes")) {                             /* CLASS_* */
        ch->player.clss = value;
        for (int i = 0; i <= MAX_LEVEL_IND; i++) ch->player.level[i] = value >> i & 1;
    }
    else if (!strcmp(what, "level")) ch->player.maxlevel = value;
    else if (!strcmp(what, "position")) GET_POS(ch) = value;
    else if (!strcmp(what, "sex")) ch->player.sex = value;
    /* The number of a character who is in this body. */
    else if (!strcmp(what, "shape_of")) ch->orig = who[value];
    /* Which kind of monster: 0 or 1, for a driver that gives 1 something of its own. */
    else if (!strcmp(what, "kind")) ch->nr = value;
    else {
        fprintf(stderr, "nobody can be %s\n", what);
        exit(2);
    }
}

/* Whether it was one of these requests. Each is answered with "done". */
static bool land_obey(char *kind)
{
    if (!strcmp(kind, "new")) start_again();
    else if (!strcmp(kind, "room")) new_room();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "item")) new_item();
    else if (!strcmp(kind, "gives")) gives();
    else if (!strcmp(kind, "put")) put();
    else if (!strcmp(kind, "be")) be();
    else return false;
    puts("done");
    return true;
}

/* Reads requests until there are no more. `obey` answers those that are not of the land. */
static int land_serve(bool (*obey)(char *kind))
{
    char *request = 0;
    size_t size = 0;

    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    CREATE(mob_index, struct index_data, 2);
    CREATE(obj_index, struct index_data, 1);
    CREATE(zone_table, struct zone_data, 1);
    top_of_mobt = 1;

    while (getline(&request, &size, stdin) > 0) {
        char *kind = strtok(request, " \n");
        if (!kind || !(land_obey(kind) || obey(kind))) {
            fprintf(stderr, "no such request: %s\n", kind ? kind : "");
            return 2;
        }
        if (rooms == MOST || characters == MOST || items == MOST) return 3;
        fflush(stdout);
    }
    return 0;
}
