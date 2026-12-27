/* A small land that a test lays out in the C++ server: rooms, and who and what is in them. A driver
 * that needs one includes this after main.c, and hands what land_obey() does not know to its own
 * requests. conformance::land has the other end.
 *
 * Each request is a line. Rooms, characters and items count from 0, a text is in hexadecimal, and "-"
 * is an empty one.
 *
 *   new FIRST                    start again, with nothing there. The number of the first room is FIRST,
 *                                and the others follow
 *   room FLAGS NIGHT             NIGHT: neither sun nor moon reaches it
 *   character ROOM NAMES SHORT   a player, standing; ROOM -1 is nowhere. NAMES are the words that
 *                                mean them, and SHORT is what others read
 *   item FLAGS NAMES SHORT       ITEM_*; it is nowhere
 *   gives I ON BY                this, too, up to five times: APPLY_*, and how much or which flags
 *   put I room|carried|inside N  out of nowhere and in there
 *   put I worn N SLOT            the same with equip_char
 *   be C WHAT VALUE              as be() has it
 *   called C WHICH TEXT          WHICH: "description", "long", or "title"
 *   shown R SECTOR NAME DESCRIPTION
 *                                what one sees of a room
 *   exit R DIR TO FLAGS KEYWORD DESCRIPTION
 *                                TO is the number of a room; EX_*
 *   like I TYPE LEVEL V0 V1 V2 V3 DESCRIPTION ACTION
 *                                ITEM_*, and what one sees of an item where it lies
 *   costs I RENT                 the item costs so much a day in an inn, which keeps none below 0
 *   extra room|item N KEYWORDS TEXT
 *                                the next description that a word is for
 *   swept R                      this room is in a zone of its own, R + 1, which was swept, and sleeps.
 *                                Whoever is put there later wakes it. The other rooms are in the
 *                                zone that `zone` says, or in 0
 *   vitals C HIT MOST MANA MORE MOVEMENT MORE DRUNK FULL THIRST BIRTH CONSTITUTION RACE MEDITATE
 *                                hit points and the most of them, mana and what is added to the most,
 *                                the same of movement, the Unix time of the birth, and how well they
 *                                have learned to meditate. Whoever has less than one hit point lies
 *                                there as that makes them (update_pos)
 *   own C STR DEX INT WIS CON CHA MORE BIRTH SINCE WEIGHT HEIGHT PLAYED HERO GOLD BANK
 *       PARA ROD PETRI BREATH SPELL IMMUNE RESISTANT SUSCEPTIBLE RACE MOST MANA MANA+ MOVEMENT
 *       MOVEMENT+ ARMOR HIT DAMAGE DICE SIDES DRUNK FULL THIRST EXPERIENCE WIMPY OFFICE POOFS
 *       DROPPED
 *                                what else somebody may ask about themselves: MORE is behind a strength
 *                                of 18, they play SINCE this Unix time and PLAYED seconds before, MOST
 *                                is of hit points, MANA+ is added to the most, HIT and DAMAGE are what
 *                                they have besides, OFFICE is what a god is, POOFS are the
 *                                BIT_POOF_* of a god, and they have lost their link so often as
 *                                DROPPED says */

#include "fight.h"
#include "find.h"
#include "handler.h"
#include "magicutils.h"
#include "race.h"
#include "spells.h"
#include "texts.h"
#include "util_str.h"
#include "utility.h"

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern array_t character_list, object_list;

enum { MOST = 1024 };

static int first_room, rooms, characters, items;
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
    forget_texts();
    /* Nothing of the last time is given back. */
    character_list.first = character_list.last = 0;
    object_list.first = object_list.last = 0;
    for (int r = 0; r < rooms; r++) {
        room_db[first_room + r] = 0;
        zone_table[1 + r].swapped = 0;
    }
    rooms = characters = items = 0;
    first_room = number();
}

static void swept(void)
{
    int room = number();
    room_db[first_room + room]->zone = 1 + room;
    zone_table[1 + room].swapped = 1;
}

static void new_room(void)
{
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = first_room + rooms;
    rp->name = strdup("A room");
    rp->room_flags = number();
    rp->dark = number();
    room_db[first_room + rooms++] = rp;
    top_of_world = first_room + rooms;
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
    if (room >= 0) char_to_room(ch, first_room + room);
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

/* As the files are read: an empty one is none. */
static char *text_or_none(void)
{
    char *is = text();
    return *is ? strdup(is) : 0;
}

static void called(void)
{
    struct char_data *ch = who[number()];
    char *which = word();
    sstring_t *is = ss_make(text());

    if (!strcmp(which, "description")) ch->player.description = is;
    else if (!strcmp(which, "long")) ch->player.long_descr = is;
    else if (!strcmp(which, "title")) ch->player.title = is;
    else if (!strcmp(which, "heard")) ch->player.sounds = is;         /* in the room, and next door */
    else if (!strcmp(which, "far")) ch->player.distant_snds = is;
    else {
        fprintf(stderr, "nobody has a %s\n", which);
        exit(2);
    }
}

static void shown(void)
{
    struct room_data *rp = room_db[first_room + number()];
    rp->sector_type = number();
    rp->name = text_or_none();
    rp->description = text_or_none();
}

static void zone(void)
{
    struct room_data *rp = room_db[first_room + number()];
    rp->zone = number();
}

static void new_exit(void)
{
    struct room_data *rp = room_db[first_room + number()];
    struct room_direction_data **exit = &rp->dir_option[number()];
    CREATE(*exit, struct room_direction_data, 1);
    (*exit)->to_room = number();
    (*exit)->exit_info = number();
    (*exit)->keyword = text_or_none();
    (*exit)->general_description = text_or_none();
}

static void like(void)
{
    struct obj_data *obj = what[number()];
    obj->obj_flags.type_flag = number();
    obj->obj_flags.level = number();
    for (int v = 0; v < 4; v++) obj->obj_flags.value[v] = number();
    obj->description = ss_make(text());
    obj->action_description = ss_make(text());
}

static void new_extra(void)
{
    char *kind = word();
    long n = number();
    struct extra_descr_data **last = strcmp(kind, "room")
                                         ? &what[n]->ex_description
                                         : &room_db[first_room + n]->ex_description;
    while (*last) last = &(*last)->next;
    CREATE(*last, struct extra_descr_data, 1);
    (*last)->keyword = text_or_none();
    (*last)->description = text_or_none();
}

static void put(void)
{
    struct obj_data *obj = what[number()];
    char *place = word();
    long n = number();

    if (!strcmp(place, "room")) obj_to_room(obj, first_room + n);
    else if (!strcmp(place, "carried")) obj_to_char(obj, who[n]);
    else if (!strcmp(place, "inside")) obj_to_obj(obj, what[n]);
    else if (!strcmp(place, "worn")) equip_char(who[n], obj, number());
    else {
        fprintf(stderr, "nothing can be put %s\n", place);
        exit(2);
    }
}

/* Somebody is in this body, and if it is their shape, the server gives it all that is theirs. How
 * wounded it is, a scene says itself. */
static void goes_into(struct char_data *own, struct char_data *body)
{
    int hit_points = GET_HIT(body);

    body->orig = own;
    if (!IS_SET(body->specials.mob_act, ACT_POLYSELF)) return;
    if (!own->skills) SpaceForSkills(own);
    SwitchStuff(own, body);
    GET_HIT(body) = hit_points;
}

/* Of most people a scene does not say what they have learned. */
static void knows(struct char_data *ch, int skill, int percent)
{
    if (!ch->skills) CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    learns(ch, skill, percent);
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
    else if (!strcmp(what, "groups")) ch->player.godinfo.cmdset = value;    /* GCMD_* */
    else if (!strcmp(what, "invisible")) ch->invis_level = value;
    else if (!strcmp(what, "sees")) ch->specials.see_invis_level = value;
    else if (!strcmp(what, "classes")) {                             /* CLASS_* */
        ch->player.clss = value;
        for (int i = 0; i <= MAX_LEVEL_IND; i++) ch->player.level[i] = value >> i & 1;
    }
    else if (!strcmp(what, "level")) {
        /* In each class that they have, so after "classes". Without any it is that of a warrior, as
         * db.mobile.c has it for every monster. */
        ch->player.maxlevel = value;
        for (int i = 0; i <= MAX_LEVEL_IND; i++)
            if (GET_LEVEL(ch, i)) GET_LEVEL(ch, i) = value;
        if (!ch->player.clss) GET_LEVEL(ch, WARRIOR_LEVEL_IND) = value;
    }
    else if (!strcmp(what, "position")) GET_POS(ch) = value;
    else if (!strcmp(what, "sex")) ch->player.sex = value;
    else if (!strcmp(what, "default")) ch->specials.default_pos = value;
    else if (!strcmp(what, "alignment")) GET_ALIGNMENT(ch) = value;
    else if (!strcmp(what, "hit_points")) GET_HIT(ch) = value;
    else if (!strcmp(what, "most_hit_points")) ch->points.max_hit = value;
    else if (!strcmp(what, "more")) AFF2_FLAGS(ch) = value;          /* AFF2_* */
    else if (!strcmp(what, "searching")) knows(ch, SKILL_SEARCH, value);
    else if (!strcmp(what, "knows")) knows(ch, value, number());    /* SKILL_*, SPELL_*, and percent */
    /* The same numbers. Of "paid" also who pays, and how much. */
    else if (!strcmp(what, "under") || !strcmp(what, "paid")) {
        struct affected_type *af;
        CREATE(af, struct affected_type, 1);
        af->type = value;
        if (!strcmp(what, "paid")) {
            af->caster = who[number()];
            af->mana_cost = number();
        }
        af->next = ch->affected;
        ch->affected = af;
    }
    else if (!strcmp(what, "hands")) {                               /* TYPE_*, by a form */
        for (struct affected_type *af = ch->affected; af; af = af->next)
            if (af->type == SKILL_FORM) af->bare_hands = value;
    }
    /* The number of a character whom they ride, or fight. */
    else if (!strcmp(what, "riding")) {
        MOUNTED(ch) = who[value];
        RIDDEN(who[value]) = ch;
    }
    else if (!strcmp(what, "fighting")) ch->specials.fighting = who[value];
    else if (!strcmp(what, "hit")) GET_HIT(ch) = value;
    else if (!strcmp(what, "mana")) GET_MANA(ch) = value;
    else if (!strcmp(what, "move")) GET_MOVE(ch) = value;
    else if (!strcmp(what, "int")) ch->abilities.intel = value;
    else if (!strcmp(what, "beat")) ch->specials.tick = value;
    else if (!strcmp(what, "guild")) ch->player.guildinfo.guildnumber = value;
    else if (!strcmp(what, "seems_of_guild")) ch->in_guild = value;
    else if (!strcmp(what, "agreed")) ch->player.pkillinfo.flags = value ? CAN_PKILL : 0;
    else if (!strcmp(what, "kills")) ch->player.pkillinfo.count = value;
    else if (!strcmp(what, "killed")) ch->player.pkillinfo.killed = value;
    else if (!strcmp(what, "idle")) ch->specials.timer = value;
    /* The number of a character who is in this body. */
    else if (!strcmp(what, "shape_of")) goes_into(who[value], ch);
    /* Which kind of monster. A driver may give 0 or 1 something of its own. */
    else if (!strcmp(what, "kind")) ch->nr = value;
    else if (!strcmp(what, "kind_number")) mob_index[ch->nr].virt = value;
    else {
        fprintf(stderr, "nobody can be %s\n", what);
        exit(2);
    }
}

static void vitals(void)
{
    struct char_data *ch = who[number()];

    GET_HIT(ch) = number();
    ch->points.max_hit = number();
    GET_MANA(ch) = number();
    ch->points.max_mana = number();
    GET_MOVE(ch) = number();
    ch->points.max_move = number();
    GET_COND(ch, DRUNK) = number();
    GET_COND(ch, FULL) = number();
    GET_COND(ch, THIRST) = number();
    ch->player.time.birth = number();
    ch->abilities.con = number();
    GET_RACE(ch) = number();
    knows(ch, SKILL_MEDITATE, number());
    if (GET_HIT(ch) < 1) update_pos(ch);
}

static void own(void)
{
    struct char_data *ch = who[number()];

    ch->abilities.str = number();
    ch->abilities.dex = number();
    ch->abilities.intel = number();
    ch->abilities.wis = number();
    ch->abilities.con = number();
    ch->abilities.cha = number();
    ch->abilities.str_add = number();
    ch->player.time.birth = number();
    ch->player.time.logon = number();
    ch->player.weight = number();
    ch->player.height = number();
    ch->player.time.played = number();
    ch->points.hero_points = number();
    GET_GOLD(ch) = number();
    GET_BANK(ch) = number();
    for (int i = 0; i < 5; i++) ch->specials.apply_saving_throw[i] = number();
    ch->M_immune = number();
    ch->immune = number();
    ch->susc = number();
    GET_RACE(ch) = number();
    ch->points.max_hit = number();
    GET_MANA(ch) = number();
    ch->points.max_mana = number();
    GET_MOVE(ch) = number();
    ch->points.max_move = number();
    ch->points.armor = number();
    GET_HITROLL(ch) = number();
    GET_DAMROLL(ch) = number();
    ch->specials.damnodice = number();
    ch->specials.damsizedice = number();
    for (int i = 0; i < 3; i++) GET_COND(ch, i) = number();         /* DRUNK, FULL, THIRST */
    GET_EXP(ch) = number();
    GET_WIMPY(ch) = number();
    ch->player.godinfo.position = number();
    ch->specials.pmask = number();
    ch->drop_count = number();
}

/* Whether it was one of these requests. Each is answered with "done". */
/* Without an answer. */
static bool land_happens(char *kind)
{
    if (!strcmp(kind, "new")) start_again();
    else if (!strcmp(kind, "room")) new_room();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "item")) new_item();
    else if (!strcmp(kind, "gives")) gives();
    else if (!strcmp(kind, "put")) put();
    else if (!strcmp(kind, "be")) be();
    else if (!strcmp(kind, "called")) called();
    else if (!strcmp(kind, "shown")) shown();
    else if (!strcmp(kind, "zone")) zone();
    else if (!strcmp(kind, "exit")) new_exit();
    else if (!strcmp(kind, "like")) like();
    else if (!strcmp(kind, "of_a_kind")) what[number()]->item_number = 0;
    else if (!strcmp(kind, "costs")) {
        struct obj_data *obj = what[number()];
        obj->obj_flags.cost_per_day = number();
    } else if (!strcmp(kind, "extra")) new_extra();
    else if (!strcmp(kind, "swept")) swept();
    else if (!strcmp(kind, "vitals")) vitals();
    else if (!strcmp(kind, "own")) own();
    else return false;
    return true;
}

static bool land_obey(char *kind)
{
    if (!land_happens(kind)) return false;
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
    /* In front is that of whoever and whatever is of no kind, as in the server. */
    CREATE(mob_index, struct index_data, 3 + MOST);
    CREATE(obj_index, struct index_data, 2 + MOST);
    mob_index++;
    obj_index++;
    obj_index[0].virt = 1;
    CREATE(zone_table, struct zone_data, 1 + MOST);
    /* As in world.rs. */
    zone_table[0].name = (char *)"Town";
    zone_table[1].name = (char *)"Wood";
    zone_table[2].name = (char *)"Field";
    top_of_mobt = 1 + MOST;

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
