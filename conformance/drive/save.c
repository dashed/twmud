/* What the server makes of a player's save, and what it saves again: this program is linked with
 * the server's own objects (compile::driver) and has nothing in it that reads or writes a save.
 *
 *   save                 in the folder that the server would run in
 *
 * Its input is a request on each line:
 *
 *   login NAME           reads players.d/x/NAME in the two steps of a login: the character when the
 *                        name is typed, and the aliases and items when they enter the game. Answers
 *                        "read" and all that the server then holds of them, or "refused 1" or
 *                        "refused 2" with the step
 *   save ROOM TIME       SaveChar at this time, as a character who leaves the game in ROOM does it.
 *                        Answers "saved" and what the server holds then, or "refused"
 *   spells               what the server has to know of spells and skills to read a save: of each
 *                        that has a name its number, 1 if it is a skill, and the least level in
 *                        each class
 *   races                the best dexterity of each race from -1 to 127
 *
 * A line of an answer has a tab between a name and its value. Text is as it is in memory, with \xNN
 * for each byte that is not printable ASCII and for the backslash. An item is "item N" and where
 * it is: "worn PLACE", "carried" or "in M". They are counted from the first that is worn, each
 * followed by what is in it, and then in the order in which they are carried. Every answer ends
 * with an empty line. */

#define main server_main
#include "main.c"
#undef main

#include "array.h"
#include "events.h"
#include "handler.h"
#include "race.h"
#include "recept.h"
#include "spells.h"
#include "spelltab.h"
#include "utility.h"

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
            printf("skill %d\t%d %d\n", i, ch->skills[i].learned, byte != 0);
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
    N("guild", in_guild);
    N("saved guild", saved_guild);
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

    /* Which version was read, and that all of it was: the test knows both. */
    rest.file_version = fresh.file_version;
    rest.whole = fresh.whole;
    number_of("nothing else", !memcmp(&rest, &fresh, sizeof(rest)));
}

int main(void)
{
    static char line[256], name[64];
    struct char_data *ch = 0;
    long room, at;
    int i, j;

    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    event_init();
    boot_objects(OBJ_FILE);
    assign_max_race_attributes();
    assign_spell_pointers();
    count_objects = FALSE;

    while (fgets(line, sizeof(line), stdin)) {
        if (sscanf(line, "login %63s", name) == 1) {
            if (ch) free_char(ch);
            if (!(ch = LoadChar(0, name, READ_FIRST)))
                puts("refused 1");
            else if (!LoadChar(ch, name, READ_SECOND)) {
                puts("refused 2");
                free_char(ch);
                ch = 0;
            } else {
                ch->whole = TRUE;
                puts("read");
                print(ch);
            }
        } else if (ch && sscanf(line, "save %ld %ld", &room, &at) == 2) {
            now = at;
            puts(SaveChar(ch, room, FALSE) ? "refused" : "saved");
            print(ch);
        } else if (!strcmp(line, "spells\n")) {
            for (i = 0; i <= spell_count; i++) {
                struct spell_info *spell = spell_by_number(i);
                if (!spell) continue;
                printf("spell %d\t%d", i, IS_SET(spell->targets, TAR_SKILL) ? 1 : 0);
                for (j = 0; j <= MAX_LEVEL_IND; j++) printf(" %d", spell->min_level[j]);
                putchar('\n');
            }
        } else if (!strcmp(line, "races\n")) {
            static struct char_data one;
            for (i = -1; i <= 127; i++) {
                one.race = i;
                printf("race %d\t%d\n", i, Find_Att_by_Race(&one)->dex_max);
            }
        } else
            return 2;
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
