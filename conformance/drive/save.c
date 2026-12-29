/* What the server makes of a player's save, and what it saves again: this program is linked with
 * the server's own objects (compile::driver) and has nothing in it that reads or writes a save.
 *
 *   save                 in the folder that the server would run in
 *
 * Its input is a request on each line:
 *
 *   login NAME [poor]    reads players.d/x/NAME in the two steps of a login: the character when the
 *                        name is typed, and the aliases and items when they enter the game, or for
 *                        `poor`, who cannot pay the rent, the aliases alone. Answers "read" and all
 *                        that the server then holds of them, or "refused 1" or "refused 2" with the
 *                        step
 *   save ROOM TIME       SaveChar at this time, as a character who leaves the game in ROOM does it.
 *                        Answers "saved" and what the server holds then, or "refused"
 *   leave ROOM TIME      SaveChar and extract_char, as for somebody who quits. Answers "left", or
 *                        "refused" and they are still there
 *   rename NAME          RenameChar, as a god does it. Answers "done" or "refused", three corpses
 *                        with their owners and what the server holds
 *   rise CLASS SEED      advance_level in the class with this number, with the C library's numbers from
 *                        this seed. Answers "rose" with the number that it would give next, and what
 *                        the server holds
 *   rent ROOM TIME       ChargeRent, as they come into the game at this time and were in ROOM until then.
 *                        Answers "broke" or "paid", what they have then, what they read, and each line
 *                        for the log
 *   count NUMBER         how many items of this number the server believes to exist
 *   found NUMBER         there is a guild with this number from now on. Until then there is none.
 *                        Answers "done", or "refused" for a number that no guild can have
 *   excluded NUMBER      excluded_item: whether an inn does not count such an item. 1 if so
 *
 * And what changes that number, for spec/counts.spock. Only the reset says more than "done".
 * What lies about is in no room here.
 *
 *   make KIND            make_object. It lies about
 *   zone KIND MOST       one O command in reset_zone. Answers "made" or "full"
 *   end KIND             extract_obj, of one that lies about
 *   take KIND, drop KIND     obj_to_char and obj_from_char
 *   destroy              whoever plays is deleted, as do_zap does it
 *   delete NAME          DelChar, as at the menu
 *   chpwd NAME WORD      do_passwd
 *   gift NAME KIND       somebody at the menu gets one that lies about, as from an auction
 *   counts KIND          four numbers: how many the server believes to exist, how many lie about, how
 *                        many the character has, and whether the server counts at all
 *   fresh                what the server knows now is what a `restart` brings back
 *   restart              it ends, and begins again
 *
 * And what happens to a character in the game, for spec/logins.spock. Items are called by their name,
 * and spells and skills by their number. Each is answered with "done" and all that the server holds.
 *
 *   item NAME KIND RENT BY   a new one, carried, that adds BY to the hit points of whoever wears it
 *   wear NAME SLOT           equip_char, from wherever it is
 *   carry NAME               obj_to_char
 *   inside NAME BAG          obj_to_obj
 *   gone NAME                extract_obj
 *   cast SPELL HOURS BY      affect_to_char, with something that adds BY to their hit points
 *   over SPELL               affect_remove
 *   hour SPELL               affect_event, as the server does when its hour is over
 *   clear FLAGS              these of affected_by are taken away, whatever gives them
 *   rots NAME HOW HOURS      it is gone after so many hours from now on: HOW is as in drive/recovery.c
 *   pass TIME                an hour passes for them in a street, from this time on: 300 pulses, with
 *                            give_regens in the first and the events of each
 *
 * A line of an answer has a tab between a name and its value. Text is as it is in memory, with \xNN
 * for each byte that is not printable ASCII and for the backslash. An item is "item N" and where
 * it is: "worn PLACE", "carried" or "in M". They are counted from the first that is worn, each
 * followed by what is in it, and then in the order in which they are carried. Every answer ends
 * with an empty line. */

#define main server_main
#include "main.c"
#undef main
#include "draws.h"

#include <sys/wait.h>

#include "act.h"
#include "array.h"
#include "events.h"
#include "guilds.h"
#include "handler.h"
#include "race.h"
#include "recept.h"
#include "spells.h"
#include "spelltab.h"
#include "utility.h"

/* For a reset in the counts model, each item gets its ordinary properties and
   the percentile roll is one. All other requests keep the original generator. */
#define number_range rolled_range
#define number_percent rolled_percent
#include "xrand.c"
#undef number_percent
#undef number_range
static bool counting_a_reset;
int number_percent(void) { return counting_a_reset ? 1 : rolled_percent(); }
int number_range(int from, int to)
{
    if (!counting_a_reset) return rolled_range(from, to);
    return from == 1 && to == 1000 ? to : from;
}

extern struct Guild guilds[];

#ifndef __THROW
#define __THROW
#endif

/* ---- What the server asks the C library ---- */

static time_t now = 1;
time_t time(time_t *to) __THROW
{
    if (to) *to = now;
    return now;
}

/* The copy of a god's save. */
int system(const char *) { return 0; }

/* ---- Printing ---- */

static void text(const char *name, const char *s)
{
    printf("%s\t", name);
    for (; s && *s; s++)
        if (*s >= ' ' && *s < 127 && *s != '\\')
            putchar(*s);
        else
            printf("\\x%02x", (unsigned char)*s);
    putchar('\n');
}

static void number_of(const char *name, long long value) { printf("%s\t%lld\n", name, value); }

/* Each field that is printed is given back the value that a new character has. What is then left is
 * what the server set and this program does not say. */
#define N(name, field) (number_of(name, rest.field), rest.field = fresh.field)
#define S(name, field) (text(name, rest.field), rest.field = fresh.field)
#define SS(name, field) (text(name, rest.field ? ss_data(rest.field) : 0), rest.field = fresh.field)

static int items;

static void print_item(struct obj_data *o, const char *where)
{
    char inside[32];
    int i, me = items++;

    printf("item %d\t%s\n", me, where);
    number_of("number", o->item_number >= 0 ? obj_index[o->item_number].virt
                                            : (unsigned short)o->saved_number);
    number_of("kind", o->obj_flags.type_flag);
    number_of("wear", o->obj_flags.wear_flags);
    for (i = 0; i < 4; i++) number_of("value", o->obj_flags.value[i]);
    number_of("flags", o->obj_flags.extra_flags);
    number_of("weight", o->obj_flags.weight);
    number_of("weight inside", o->obj_flags.cont_weight);
    number_of("timer", o->obj_flags.timer);
    number_of("cost", o->obj_flags.cost);
    number_of("rent", o->obj_flags.cost_per_day);
    number_of("level", o->obj_flags.level);
    number_of("durability", o->obj_flags.durability);
    number_of("encumbrance", o->obj_flags.encumbrance);
    number_of("no loot", o->obj_flags.no_loot);
    text("name", o->name ? ss_data(o->name) : 0);
    text("short", o->short_description ? ss_data(o->short_description) : 0);
    text("description", o->description ? ss_data(o->description) : 0);
    text("action", o->action_description ? ss_data(o->action_description) : 0);
    for (i = 0; i < MAX_OBJ_AFFECT; i++)
        printf("effect\t%d %ld\n", o->affected[i].location, o->affected[i].modifier);
    sprintf(inside, "in %d", me);
    for (o = o->contains; o; o = o->next_content) print_item(o, inside);
}

static void print(struct char_data *ch)
{
    static struct char_data rest, fresh;
    struct affected_type *a;
    struct obj_data *o;
    char where[32];
    int i;

    clear_char(&fresh);
    memcpy(&rest, ch, sizeof(rest));

    for (i = 0; i < MAX_TONGUE; i++) {
        unsigned char byte;
        memcpy(&byte, &ch->player.talks[i], 1);
        number_of("tongue", byte);
    }
    memset(rest.player.talks, 0, sizeof(rest.player.talks));
    N("rent", rent_cost);
    SS("name", player.name);
    SS("short", player.short_descr);
    SS("description", player.description);
    SS("title", player.title);
    S("password", pwd);
    N("birth", player.time.birth);
    N("played", player.time.played);
    N("logon", player.time.logon);
    N("home", player.hometown);
    N("room", in_room);
    N("weight", player.weight);
    N("height", player.height);
    N("sex", player.sex);
    N("classes", player.clss);
    for (i = 0; i < MAX_CLASS; i++) N("level", player.level[i]);
    for (i = 0; i < MAX_CLASS; i++) N("highest level", player.max_level[i]);
    N("maxlevel", player.maxlevel);
    N("minlevel", player.minlevel);
    N("race", race);
    N("strength", abilities.str);
    N("strength added", abilities.str_add);
    N("intelligence", abilities.intel);
    N("wisdom", abilities.wis);
    N("dexterity", abilities.dex);
    N("constitution", abilities.con);
    N("charisma", abilities.cha);
    int counts[] = {GET_STR(ch), GET_ADD(ch), GET_DEX(ch), GET_CON(ch), GET_INT(ch), GET_WIS(ch),
                    GET_CHA(ch), STRENGTH_APPLY_INDEX(ch)};
    for (int i = 0; i < 8; i++) printf("as it counts\t%d\n", counts[i]);
    N("mana", points.mana);
    N("most mana", points.max_mana);
    N("hit", points.hit);
    N("most hit", points.max_hit);
    N("move", points.move);
    N("most move", points.max_move);
    N("armor", points.armor);
    N("gold", points.gold);
    N("bank", points.bankgold);
    N("experience", points.exp);
    N("hitroll", points.hitroll);
    N("damroll", points.damroll);
    N("bare hand size", points.bhsize_mod);
    N("bare hand number", points.bhnum_mod);
    N("dice", specials.damnodice);
    N("sides", specials.damsizedice);
    N("hero", points.hero_points);
    N("alignment", specials.alignment);
    N("practices", specials.spells_to_learn);
    N("flags", specials.flags);
    N("invisible", invis_level);
    N("trust", player.trust);
    for (i = 0; i < MAX_SKILLS; i++) {
        unsigned char byte;
        memcpy(&byte, &ch->skills[i].recognise, 1);
        if (ch->skills[i].learned || byte)
            printf("skill %d\t%d %d\n", i, (int)ch->skills[i].learned, byte != 0);
    }
    rest.skills = 0;
    for (i = 0; i < 5; i++) N("saving throw", specials.apply_saving_throw[i]);
    for (i = 0; i < 3; i++) N("condition", specials.conditions[i]);
    for (i = 0, a = ch->affected; a; a = a->next, i++)
        printf("affect %d\t%d %d %ld %d %ld\n", i, a->type, a->duration, a->modifier, a->location,
               a->bitvector);
    rest.affected = 0;
    N("affected", specials.affected_by[0]);
    N("affected 2", specials.affected_by[1]);
    N("immune", immune);
    N("meta immune", M_immune);
    N("susceptible", susc);
    N("poof mask", specials.pmask);
    S("poofin", specials.poofin);
    S("poofout", specials.poofout);
    N("delete", delete_flag);
    S("prompt", specials.prompt);
    printf("guild\t%d\n", shown_guild(ch));
    N("own guild", in_guild);
    N("guild level", guild_level);
    N("channels", channels);
    S("host", specials.hostname);
    rest.res_info.valid = rest.res_info.valid != 0;
    if (!rest.res_info.valid) rest.res_info = fresh.res_info;
    N("reserve", res_info.valid);
    N("reserve class", res_info.clss);
    N("reserve level", res_info.level);
    N("reserve experience", res_info.exp);
    N("wimpy", specials.wimpy);
    N("mother", player.mother);
    N("father", player.father);
    N("upbringing", player.upbringing);
    N("age 12", player.age12);
    N("age 13", player.age13);
    N("age 14", player.age14);
    N("guild number", player.guildinfo.guildnumber);
    N("guild flags", player.guildinfo.guildflags);
    N("guild spare", player.guildinfo.spare);
    printf("in guild\t%d\n", ch->player.guildinfo.inguild());
    N("god position", player.godinfo.position);
    N("god commands", player.godinfo.cmdset);
    N("log", log_flags);
    N("pkill flags", player.pkillinfo.flags);
    N("pkill count", player.pkillinfo.count);
    N("pkill killed", player.pkillinfo.killed);
    N("hp system", player.hpsystem);
    N("dropped", drop_count);
    for (i = 0; ch->aliases && i < MAX_ALIAS_SAVE; i++)
        if (ch->aliases->pattern[i] && strcmp(ch->aliases->pattern[i], "!")) {
            text("alias", ch->aliases->pattern[i]);
            text("for", ch->aliases->alias[i]);
        }
    rest.aliases = 0;
    N("position", specials.position);
    N("carried weight", specials.carry_weight);
    N("carried items", specials.carry_items);

    items = 0;
    for (i = 0; i < MAX_WEAR; i++) {
        sprintf(where, "worn %d", i);
        if ((o = ch->equipment[i])) print_item(o, where);
        rest.equipment[i] = 0;
    }
    for (o = ch->carrying; o; o = o->next_content) print_item(o, "carried");
    rest.carrying = 0;

    /* What the strength is worked out from, which is compared above. */
    rest.own_str = fresh.own_str;
    rest.str_steps = fresh.str_steps;
    /* Which version was read, and that all of it was: the test knows both. */
    rest.file_version = fresh.file_version;
    rest.whole = fresh.whole;
    /* That their items count, which `counts` tells of. */
    rest.in_world = fresh.in_world;
    number_of("nothing else", !memcmp(&rest, &fresh, sizeof(rest)));
}

/* ---- What happens in the game ---- */

extern array_t character_list, object_list;
struct obj_data *create_object(void);
int affect_event(struct affected_type *aff, int now);

static struct obj_data *find(struct obj_data *list, const char *name)
{
    struct obj_data *found;

    for (; list; list = list->next_content) {
        if (!strcmp(ss_data(list->name), name)) return list;
        if ((found = find(list->contains, name))) return found;
    }
    return 0;
}

static struct obj_data *item_of(struct char_data *ch, const char *name)
{
    struct obj_data *o = find(ch->carrying, name);

    for (int i = 0; !o && i < MAX_WEAR; i++)
        if (ch->equipment[i]) {
            if (!strcmp(ss_data(ch->equipment[i]->name), name)) o = ch->equipment[i];
            else o = find(ch->equipment[i]->contains, name);
        }
    if (!o) exit(3); /* whoever asks knows what is there */
    return o;
}

static struct affected_type *spell_of(struct char_data *ch, int type)
{
    struct affected_type *a = ch->affected;

    while (a && a->type != type) a = a->next;
    if (!a) exit(3);
    return a;
}

/* The way out of each place that the commands take. */
static void take_out(struct obj_data *o)
{
    if (o->carried_by) obj_from_char(o);
    else if (o->equipped_by) unequip_char(o->equipped_by, o->eq_pos);
    else if (o->in_obj) obj_from_obj(o);
}

/* ---- An hour ---- */

extern int pulse;
extern struct room_data *room_db[];
int corpse_timer(object_event *event, long now);
int pc_corpse_timer(object_event *event, long now);
int scraps_timer(object_event *event, long now);
int reimb_timer(object_event *event, long now);

/* As make_corpse, scrap and do_reimb ask for it, which all have it in a function of their own. */
static void rots(struct obj_data *o, int how, int hours)
{
    static const event_func timers[] = {(event_func)corpse_timer, (event_func)pc_corpse_timer,
                                        (event_func)scraps_timer, (event_func)reimb_timer};
    object_event *event;
    char name[] = "rots";

    CREATE(event, object_event, 1);
    event->object = o;
    o->obj_flags.timer = hours;
    o->corpse_timer = event_queue_pulse((event_t *)event, pulse, timers[how], name);
}

/* They are nowhere before and after it, as there is no world here. */
static void pass(struct char_data *ch)
{
    enum { STREET = 1800 };
    static struct room_data street;
    int before = ch->in_room;

    if (!zone_table) CREATE(zone_table, struct zone_data, 1);
    street.number = STREET;
    street.sector_type = SECT_CITY;
    room_db[STREET] = &street;
    top_of_world = STREET;
    char_to_room(ch, STREET);
    for (int i = 0; i < PULSE_PER_MUD_HOUR; i++) {
        pulse = (pulse + 1) % PULSE_PER_MUD_HOUR;
        if (!pulse) give_regens(pulse);
        event_process(pulse);
    }
    char_from_room(ch);
    ch->in_room = before;
    ch->specials.timer = 0; /* they are not idle */
}

static bool happens(struct char_data *ch, const char *line)
{
    char name[64], other[64];
    int a, b, c;
    struct obj_data *o;

    if (sscanf(line, "item %63s %d %d %d", name, &a, &b, &c) == 4) {
        o = create_object();
        o->item_number = -1;
        o->saved_number = -1;
        o->in_room = NOWHERE;
        o->eq_pos = -1;
        o->name = ss_make(name);
        o->short_description = ss_make(name);
        o->description = ss_make(name);
        o->obj_flags.type_flag = a;
        o->obj_flags.wear_flags = 1 | 2; /* to take, and for a finger */
        o->obj_flags.weight = 1;
        o->obj_flags.cost_per_day = b;
        o->affected[0].location = APPLY_HIT;
        o->affected[0].modifier = c;
        array_insert(&object_list, o);
        obj_to_char(o, ch);
    } else if (sscanf(line, "wear %63s %d", name, &a) == 2) {
        o = item_of(ch, name);
        take_out(o);
        equip_char(ch, o, a);
    } else if (sscanf(line, "carry %63s", name) == 1) {
        o = item_of(ch, name);
        take_out(o);
        obj_to_char(o, ch);
    } else if (sscanf(line, "inside %63s %63s", name, other) == 2) {
        o = item_of(ch, name);
        take_out(o);
        obj_to_obj(o, item_of(ch, other));
    } else if (sscanf(line, "gone %63s", name) == 1)
        extract_obj(item_of(ch, name));
    else if (sscanf(line, "rots %63s %d %d", name, &a, &b) == 3)
        rots(item_of(ch, name), a, b);
    else if (sscanf(line, "pass %d", &a) == 1) {
        now = a;
        pass(ch);
    } else if (sscanf(line, "cast %d %d %d", &a, &b, &c) == 3) {
        struct affected_type spell;
        memset(&spell, 0, sizeof(spell));
        spell.type = a;
        spell.duration = b;
        spell.modifier = c;
        spell.location = APPLY_HIT;
        affect_to_char(ch, &spell);
    } else if (sscanf(line, "over %d", &a) == 1)
        affect_remove(ch, spell_of(ch, a));
    else if (sscanf(line, "hour %d", &a) == 1) {
        struct affected_type *spell = spell_of(ch, a);
        event_cancel(&spell->timer, 0); /* the queue lets go of it and calls this */
        affect_event(spell, pulse);
    } else if (sscanf(line, "clear %d", &a) == 1)
        REMOVE_BIT(ch->specials.affected_by[0], a);
    else
        return false;
    return true;
}

/* ---- What changes how many there are ---- */

static int kind_of(struct obj_data *o) { return o->item_number < 0 ? -1 : ObjVnum(o); }

static int has(struct obj_data *list, int kind)
{
    int n = 0;

    for (; list; list = list->next_content)
        n += (kind_of(list) == kind) + has(list->contains, kind);
    return n;
}

static struct obj_data *lies_about(int kind, int *how_many)
{
    struct obj_data *o, *found = 0;

    EACH_OBJECT(iter, o)
    {
        if (kind_of(o) != kind || o->carried_by || o->equipped_by || o->in_obj) continue;
        if (how_many) ++*how_many;
        found = o;
    }
    END_AITER(iter);
    if (!found && !how_many) exit(3); /* whoever asks knows what is there */
    return found;
}

/* recept.c */
bool excluded_item(struct obj_data *);
int ChargeRent(struct char_data *);

static void rent(struct char_data *ch)
{
    static char lines[4096];
    struct descriptor_data *d;
    char *line, *said;
    FILE *log = stderr;
    int is_broke;

    CREATE(d, struct descriptor_data, 1);
    ch->desc = d;
    if (!(stderr = fmemopen(lines, sizeof(lines), "w"))) exit(3);
    is_broke = ChargeRent(ch);
    fclose(stderr);
    stderr = log;
    ch->desc = 0;

    puts(is_broke ? "broke" : "paid");
    number_of("gold", GET_GOLD(ch));
    number_of("bank", GET_BANK(ch));
    for (struct txt_block *block = d->output.head; block; block = block->next) text("read", block->text);
    /* slog writes the time before each. */
    for (line = strtok(lines, "\n"); line; line = strtok(0, "\n"))
        if ((said = strstr(line, " :: "))) text("log", said + 4);
}

/* A god, who is nowhere. */
static struct char_data god;

/* One reset, with only the requested command. What stays goes among the other
   items which lie about. Leave the game in the same room and zone as before. */
static bool reset_for_counts(int kind, int most)
{
    enum { COUNT_ROOM = 3001 };
    static struct room_data room;
    static struct zone_data area;
    static struct reset_com orders[2];
    struct room_data *old_room = room_db[COUNT_ROOM];
    struct zone_data *old_zones = zone_table;
    room_num old_top = top_of_world;
    int old_last = top_of_zone_table;

    room.number = COUNT_ROOM;
    room_db[COUNT_ROOM] = &room;
    top_of_world = COUNT_ROOM;
    area.top = COUNT_ROOM;
    area.cmd = orders;
    zone_table = &area;
    top_of_zone_table = 0;
    orders[0].command = 'O';
    orders[0].arg1 = real_object(kind);
    orders[0].arg2 = most;
    orders[0].arg3 = COUNT_ROOM;
    orders[1].command = 'S';
    if (room.contents || orders[0].arg1 < 0) exit(3);

    counting_a_reset = true;
    reset_zone(0, 0);
    counting_a_reset = false;
    bool made = room.contents != NULL;
    if (made != (orders[0].last_cmd != 0)) exit(3);
    if (made) {
        if (kind_of(room.contents) != kind || room.contents->in_room != COUNT_ROOM) exit(3);
        obj_from_room(room.contents);
        if (room.contents) exit(3);
    }
    top_of_zone_table = old_last;
    zone_table = old_zones;
    top_of_world = old_top;
    room_db[COUNT_ROOM] = old_room;
    return made;
}

static bool counts(struct char_data *&ch, const char *line)
{
    static char name[64], rest[256];
    int kind, most;
    struct char_data *saved;
    struct obj_data *o;

    if (sscanf(line, "zone %d %d", &kind, &most) == 2) {
        puts(reset_for_counts(kind, most) ? "made" : "full");
        return true;
    }
    if (sscanf(line, "make %d", &kind) == 1) make_object(kind, VIRTUAL | NORAND);
    else if (sscanf(line, "end %d", &kind) == 1) extract_obj(lies_about(kind, 0));
    else if (ch && sscanf(line, "take %d", &kind) == 1) obj_to_char(lies_about(kind, 0), ch);
    else if (ch && sscanf(line, "drop %d", &kind) == 1) {
        for (o = ch->carrying; o && kind_of(o) != kind;) o = o->next_content;
        if (!o) exit(3);
        obj_from_char(o);
    } else if (ch && !strcmp(line, "vanish\n")) { /* out of the game, though they were not saved */
        extract_char(ch);
        ch = 0;
    } else if (ch && !strcmp(line, "destroy\n")) {
        snprintf(name, sizeof(name), "%s", GET_IDENT(ch));
        extract_char(ch);
        ch = 0;
        DelChar(name, 0);
    } else if (sscanf(line, "delete %63s", name) == 1) DelChar(name, 0);
    else if (sscanf(line, "chpwd %255[^\n]", rest) == 1) do_passwd(&god, rest, 0);
    else if (sscanf(line, "gift %63s %d", name, &kind) == 2) {
        if (!(saved = LoadChar(0, name, READ_ALL))) exit(3);
        obj_to_char(lies_about(kind, 0), saved);
        keep_change(0, saved);
    } else if (sscanf(line, "counts %d", &kind) == 1) {
        int about = 0, theirs = 0;
        lies_about(kind, &about);
        if (ch) {
            theirs = has(ch->carrying, kind);
            for (int i = 0; i < MAX_WEAR; i++) theirs += has(ch->equipment[i], kind);
        }
        printf("counts\t%d %d %d %d\n", obj_index[real_object(kind)].number, about, theirs,
               count_objects);
        return true;
    } else
        return false;
    puts("done");
    return true;
}

/* From now on this process only waits, and a child answers. It ends when the server is to begin
 * again, and the next child knows what this one knew. */
static const int AGAIN = 77;

static void fresh(void)
{
    int status;
    pid_t child;

    while ((child = fork()) > 0) {
        waitpid(child, &status, 0);
        if (!WIFEXITED(status) || WEXITSTATUS(status) != AGAIN) _exit(1);
    }
    if (child < 0) _exit(1);
}

int main(void)
{
    static char line[256], name[64], how[64];
    struct char_data *ch = 0;
    bool poor;
    long room, at, number;
    int i, j;

    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    event_init();
    boot_objects(OBJ_FILE);
    assign_max_race_attributes();
    assign_spell_pointers();

    while (fgets(line, sizeof(line), stdin)) {
        if (sscanf(line, "login %63s %63s", name, how) >= 1) {
            if (ch) {
                array_delete(&character_list, ch);
                free_char(ch);
            }
            poor = !strcmp(how, "poor");
            *how = 0;
            if (!(ch = LoadChar(0, name, READ_FIRST)))
                puts("refused 1");
            else if (!LoadChar(ch, name, poor ? READ_ALIASES : READ_SECOND)) {
                puts("refused 2");
                free_char(ch);
                ch = 0;
            } else {
                /* as enter_game does */
                ch->whole = TRUE;
                enters_world(ch);
                array_insert(&character_list, ch);
                puts("read");
                print(ch);
            }
        } else if (ch && sscanf(line, "save %ld %ld", &room, &at) == 2) {
            now = at;
            puts(SaveChar(ch, room, FALSE) ? "refused" : "saved");
            print(ch);
        } else if (ch && sscanf(line, "leave %ld %ld", &room, &at) == 2) {
            now = at;
            if (SaveChar(ch, room, FALSE)) puts("refused");
            else {
                extract_char(ch); /* which frees whoever has no connection */
                ch = 0;
                puts("left");
            }
        } else if (ch && sscanf(line, "rename %63s", name) == 1) {
            /* Theirs, a monster's with the same words, and another player's. */
            struct obj_data bodies[3] = {};
            for (int body = 0; body < 3; ++body) {
                struct obj_data *one = &bodies[body];
                one->name = ss_make("corpse marker");
                one->char_name = body == 2 ? ss_make("PropElse") : ss_share(ch->player.name);
                one->obj_flags.type_flag = ITEM_CONTAINER;
                one->obj_flags.value[2] = 1;
                one->char_vnum = body == 1;
                array_insert(&object_list, one);
            }
            puts(RenameChar(ch, name) ? "refused" : "done");
            for (int body = 0; body < 3; ++body) {
                struct obj_data *one = &bodies[body];
                printf("%s\t%s\n", ss_data(one->name), ss_data(one->char_name));
                array_delete(&object_list, one);
                ss_free(one->char_name);
                ss_free(one->name);
            }
            print(ch);
        } else if (ch && sscanf(line, "rise %d %ld", &i, &number) == 2) {
            srandom(number);
            advance_level(ch, i);
            printf("rose %ld\n", random());
            print(ch);
        } else if (ch && sscanf(line, "rent %ld %ld", &room, &at) == 2) {
            now = at;
            ch->in_room = room;
            rent(ch);
        } else if (sscanf(line, "count %ld", &number) == 1) {
            i = real_object(number);
            printf("count\t%d\n", i < 0 ? -1 : obj_index[i].number);
        } else if (sscanf(line, "found %ld", &number) == 1) {
            bool can_be = number > 0 && number < MAXGUILDS;
            if (can_be) guilds[number].guildflags = GUILD_ACTIVE;
            puts(can_be ? "done" : "refused");
        } else if (sscanf(line, "excluded %ld", &number) == 1) {
            struct obj_data *o = make_object(number, VIRTUAL | NORAND);
            printf("excluded\t%d\n", excluded_item(o));
            extract_obj(o);
        } else if (!strcmp(line, "fresh\n")) {
            fresh();
            puts("done");
        } else if (!strcmp(line, "restart\n")) {
            _exit(AGAIN);
        } else if (counts(ch, line)) {
        } else if (ch && happens(ch, line)) {
            puts("done");
            print(ch);
        } else
            return 2;
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
