/* What effects and worn items do to a character of the server, step by step: this program is
 * linked with the server's own objects (compile::driver) and decides nothing about effects. It
 * has a character, another one who may pay for a spell with their mana, and two rooms.
 *
 *   effects FOLDER       an empty folder, for a save
 *
 * Its input is a request on each line, and bytes are in hexadecimal, "-" for none:
 *
 *   player RACE          start again: a player of this race, with 200 mana, and the other one in the
 *                        same zone, with as much
 *   monster FLAGS FLAGS2 IMMUNE NEVER SUSCEPTIBLE
 *                        start again: a monster whose kind has these flags
 *   set WHAT VALUE       change the character, or the other one, as set() below has it
 *   wear PLACE KIND VALUE WEIGHT (ON BY)...
 *                        an item of this kind, with its first value and up to 5 effects, is put on
 *   take PLACE           and taken off
 *   effect TYPE DURATION BY ON FLAGS MANA BONUS CASTER UNTIL
 *                        affect_to_char. CASTER is 1 for the other one; with UNTIL 1 it has a
 *                        procedure for its end: that of the game, if it is a form of a shifter
 *   join SHORTER WEAKER (the same words)
 *                        affect_join, with the averages of duration and strength or without
 *   stun TYPE            stun_opponent: the other one stuns them
 *   charm TYPE           they follow the other one, and MakeCharmed, as each spell and skill that
 *                        charms has it
 *   tame                 they follow the other one and have AFF_CHARM without any effect, as after
 *                        do_animal_friendship
 *   free                 stop_follower: they follow them no more
 *   end N                affect_remove of effect N of the list, from 0 on
 *   end_type TYPE        affect_from_char
 *   end_all              affect_remove_all
 *   pulses N             so many pulses of events (event_process), with the present one
 *   attack               they begin to fight the other one, whom they see (set_fighting), and then
 *                        appear, as the first blow of somebody invisible does
 *   peace                stop_fighting
 *   fog                  the other one casts faerie fog
 *   dispel LEVEL         the other one casts dispel magic at this level. From their own level on
 *                        nothing of theirs is saved, and below it that is luck
 *   start                do_start, as for a new character
 *   shape                they go into another body, as polymorph does it, and back again
 *                        (do_return), and put on again what they wore
 *   save                 write_player
 *   login                write_player, read_player as in the two steps of a login, and raw_equip
 *                        of what was worn
 *   drink, eat, taste, sip, trap
 *                        something poisoned, or a trap that sends to sleep, on a stack with other
 *                        numbers on it
 *   races, messages, throws
 *                        the tables: the flags of each race from -1 to 127, what is read when an
 *                        effect of each type ends, and what the character needs for each of the five
 *                        saving throws (BestSaveThrow). After these, two lines for each spell or
 *                        skill that charms, the second for somebody immune to charm: for each bonus
 *                        from 0 to 99, how many of the draws from 0 to 99 free them (NewSkillSave)
 *   charge SKILL LEFT    what is left of LEFT mana after charge_mana, and what the skill costs
 *   gouge LEFT           what is left of LEFT movement after do_gouge
 *   drain LEFT HAD       what is left to them of LEFT mana after do_drain_mana, what the other one
 *                        has who had HAD, and the most that this one can have
 *   back MANA MOVEMENT POINTS
 *                        mana_back and move_back. For each of the two: what they have then, and the
 *                        most that they can have. Then both after rest_fully
 *   rest MANA MOVEMENT   give_regens. For each of the two: what is left, what they gain in an hour
 *                        and the most that they can have
 *   another HIT MOST THERE YEARS MANA MOVEMENT ALIGNMENT DRUNK FULL THIRST GOLD LOSES FIGHTS FOUGHT
 *                        they have these numbers, and are so many years old. They go into a body that
 *                        can have THERE hit points, as polymorph does it. It loses so many percent of
 *                        its life, fights the other one and is fought by them, or not, and goes back
 *                        (do_return). For the new body, and then for the old one: hit points, mana,
 *                        movement, alignment, the three conditions, gold, and the two of the fight
 *   abilities KIND RACE STR ADD DEX CON INT WIS CHA
 *                        what these count for a mortal (0), a god (1) or a monster (2) of this race
 *
 * The answer to all but the tables and the last six: "text BYTES" if they read something, "log
 * BYTES" for each line that the log got of an effect that wore off or that no table knows, a line
 * with numbers and flags, "counts" with the abilities as they count, and a line for each effect of
 * the list, from its head on. Every answer ends with an empty line. */

#define main server_main
#include "main.c"
#undef main

#include <sys/stat.h>

#include "act.h"
#include "constants.h"
#include "events.h"
#include "fight.h"
#include "handler.h"
#include "multiclass.h"
#include "newsaves.h"
#include "race.h"
#include "spells.h"
#include "spelltab.h"
#include "utility.h"

#ifndef __THROW
#define __THROW
#endif

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt, pulse;
extern struct zone_data *zone_table;
extern const char *spell_wear_off_msg[];
int get_from_q(struct txt_q *queue, char *dest, int max);
void clear_aliases(struct char_data *ch);
void race_affects(int race, unsigned long bits[2]);
void raw_equip(struct char_data *ch, struct obj_data *obj, int pos);
void appear(struct char_data *ch);
void do_start(struct char_data *ch);
void do_drink(struct char_data *ch, char *argument, int cmd);
void do_eat(struct char_data *ch, char *argument, int cmd);
void do_taste(struct char_data *ch, char *argument, int cmd);
void do_sip(struct char_data *ch, char *argument, int cmd);
int BestSaveThrow(struct char_data *ch, int saveType);
void charge_mana(struct char_data *ch, int skill, int success);
void TrapSleep(struct char_data *v);
void SwitchStuff(struct char_data *giver, struct char_data *taker);
void stop_follower(struct char_data *ch);
void push_character(struct char_data *ch, struct char_data *new_ch);
void becomes_a_shape(struct char_data *ch);
void do_return(struct char_data *ch, char *argument, int cmd);
void add_follower(struct char_data *ch, struct char_data *leader, int stealth);
void MakeCharmed(struct char_data *caster, struct char_data *victim, int level, int spell_type,
                 int bonus);
void stun_opponent(struct char_data *ch, struct char_data *victim, int skill, int bonus);
void spell_faerie_fog(ubyte level, struct char_data *ch, int type, struct char_data *victim,
                      struct obj_data *obj);
void spell_dispel_magic(ubyte level, struct char_data *ch, int type, struct char_data *victim,
                        struct obj_data *obj);
int write_player(struct char_data *ch, FILE *fp, FILE *eqfp);

/* A new character begins in room 1800 (do_start). */
enum { HERE = 3001, ELSEWHERE = 3002, HOME = 1800, HOUR = 300 };

/* ---- The dice ---- */

/* Every number that the server draws is this one, so that nobody is saved by luck. */
static long drawn;
long random(void) __THROW { return drawn; }

/* ---- Who is there ---- */

static struct descriptor_data connection;
static struct char_data *hero, *other;
static struct char_data kind; /* the record of the monster */
static struct room_data rooms[2];

static struct char_data *somebody(const char *name)
{
    struct char_data *ch;
    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ss_make(name);
    ch->player.short_descr = ss_make(name);
    ch->player.sex = SEX_MALE;
    ch->abilities.str = ch->abilities.dex = ch->abilities.con = 10;
    ch->abilities.intel = ch->abilities.wis = ch->abilities.cha = 10;
    ch->points.hit = ch->points.max_hit = 100;
    ch->points.mana = ch->points.max_mana = 200;
    ch->points.move = ch->points.max_move = 100;
    ch->player.level[WARRIOR_LEVEL_IND] = 10;
    ch->player.clss = CLASS_WARRIOR;
    UpdateMaxLevel(ch);
    UpdateMinLevel(ch);
    CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    clear_aliases(ch);
    array_insert(&character_list, ch);
    return ch;
}

/* The server's log, which is stderr, is kept here: each line is "TIME :: TEXT". */
static char *logged;
static size_t log_size;

static void keep_the_log(void)
{
    stderr = open_memstream(&logged, &log_size);
    if (!stderr) exit(7);
}

/* What the log got since the last time of effects that wore off, or that no table knows. */
static void told_the_log(void)
{
    static size_t read;
    fflush(stderr);
    while (read < log_size) {
        const char *line = logged + read, *end = strchr(line, '\n');
        size_t length = end ? end - line : strlen(line);
        const char *text = strstr(line, ":: ");
        read += length + 1;
        if (!text || text > line + length) continue;
        text += 3;
        const char *unknown = strstr(text, " has an unknown effect, ");
        if (strncmp(text, "Spell ", 6) && (!unknown || unknown > line + length)) continue;
        printf("log ");
        for (; text < line + length; text++) printf("%02x", (unsigned char)*text);
        putchar('\n');
    }
}

/* What they have been told since the last time. */
static void told(void)
{
    char text[MAX_STRING_LENGTH];
    bool any = false;
    while (get_from_q(&connection.output, text, sizeof text)) {
        if (!any) printf("text ");
        any = true;
        for (char *c = text; *c; c++) printf("%02x", (unsigned char)*c);
    }
    if (any) putchar('\n');
    told_the_log();
}

static long word(void)
{
    char *w = strtok(0, " \n");
    return w ? atol(w) : 0;
}

static struct affected_type *effect_number(int n)
{
    struct affected_type *af = hero->affected;
    while (af && n--) af = af->next;
    if (!af) exit(3);
    return af;
}

static void begin_again(int race, bool monster)
{
    /* Timers of those who were there before stay where they are and go to nobody. */
    event_init();
    pulse = 0;
    drawn = 0;
    if (hero) array_delete(&character_list, hero);
    if (other) array_delete(&character_list, other);
    for (int i = 0; i < 2; i++) rooms[i].people = 0;
    rooms[1].zone = 0;
    other = somebody("Other");
    other->player.level[WARRIOR_LEVEL_IND] = 50;
    UpdateMaxLevel(other);
    char_to_room(other, HERE);
    hero = somebody("Hero");
    if (monster) {
        hero->specials.mob_act = ACT_ISNPC;
        hero->nr = 1;
        AFF_FLAGS(hero) = AFF_FLAGS(&kind);
        AFF2_FLAGS(hero) = AFF2_FLAGS(&kind);
        hero->immune = kind.immune;
        hero->M_immune = kind.M_immune;
        hero->susc = kind.susc;
    } else {
        unsigned long bits[2];
        race_affects(race, bits);
        hero->race = race;
        AFF_FLAGS(hero) = bits[0];
        AFF2_FLAGS(hero) = bits[1];
        hero->player.hpsystem = 1;
    }
    hero->desc = &connection;
    connection.character = hero;
    char_to_room(hero, HERE);
}

static void set(const char *what, long value)
{
    if (!strcmp(what, "strength")) hero->abilities.str = value;
    else if (!strcmp(what, "more")) hero->abilities.str_add = value;
    else if (!strcmp(what, "sex")) hero->player.sex = value;
    else if (!strcmp(what, "guild")) hero->in_guild = value;
    else if (!strcmp(what, "armor")) GET_AC(hero) = value;
    /* a monster is the shape of a player */
    else if (!strcmp(what, "shape")) hero->specials.mob_act |= value ? ACT_POLYSELF : 0;
    /* how well they have learned each skill, as somebody who begins to know skills only now */
    else if (!strcmp(what, "skilled")) {
        FREE(hero->skills);
        hero->skills = 0;
        SpaceForSkills(hero);
        for (int i = 0; i < MAX_SKILLS; i++) learns(hero, i, value);
    }
    /* AFF_* and AFF2_* that something else gives or takes, as a skill or a program does */
    else if (!strcmp(what, "on")) SET_BIT(AFF_FLAGS(hero), value);
    else if (!strcmp(what, "off")) REMOVE_BIT(AFF_FLAGS(hero), value);
    else if (!strcmp(what, "on2")) SET_BIT(AFF2_FLAGS(hero), value);
    else if (!strcmp(what, "off2")) REMOVE_BIT(AFF2_FLAGS(hero), value);
    /* the other one: their mana, and whether they are in the same zone */
    else if (!strcmp(what, "mana")) GET_MANA(other) = value;
    else if (!strcmp(what, "zone")) rooms[1].zone = value;
    else if (!strcmp(what, "far")) {
        char_from_room(other);
        char_to_room(other, value ? ELSEWHERE : HERE);
    }
    /* how well they know every spell and skill: how hard it is to shake off their charm. No class
     * has a level for charm, so nobody but a god has a chance with it, and it ends at once */
    else if (!strcmp(what, "learned")) {
        for (int i = 0; i <= MAX_LEVEL_IND; i++) GET_LEVEL(other, i) = MAX_MORT + 1;
        for (int i = 0; i < MAX_SKILLS; i++) learns(other, i, value);
    }
    /* what random() gives from now on */
    else if (!strcmp(what, "luck")) drawn = value;
    else if (!strcmp(what, "level")) {
        other->player.level[WARRIOR_LEVEL_IND] = value;
        UpdateMaxLevel(other);
    }
    else exit(4);
}

/* For all that no procedure ends in the game: it is there, and does nothing. */
static void until_its_end(struct char_data *, char *, int) {}

/* What ends the four forms of a shifter, as skills.c gives it to them. Extra arms let go of what
 * they hold. */
static expire_proc procedure(int type)
{
    switch (type) {
    case SKILL_FORM: return do_form;
    case SKILL_CHAMELEON: return do_chameleon;
    case SKILL_PLATE: return do_plate;
    case SKILL_LIMB: return do_limb;
    default: return until_its_end;
    }
}

static void wear(void)
{
    struct obj_data *item;
    int place = word();

    CREATE(item, struct obj_data, 1);
    item->item_number = 0;
    item->in_room = NOWHERE;
    item->name = item->short_description = ss_make("item");
    item->eq_pos = -1;
    item->obj_flags.type_flag = word();
    item->obj_flags.value[0] = word();
    item->obj_flags.weight = word();
    for (int i = 0; i < MAX_OBJ_AFFECT; i++) {
        item->affected[i].location = word();
        item->affected[i].modifier = word();
    }
    equip_char(hero, item, place);
}

static struct affected_type wanted(void)
{
    struct affected_type af;
    memset(&af, 0, sizeof af);
    af.type = word();
    af.duration = word();
    af.modifier = word();
    af.location = word();
    af.bitvector = word();
    af.mana_cost = word();
    af.save_bonus = word();
    af.caster = word() ? other : 0;
    af.expire_proc_pointer = word() ? procedure(af.type) : 0;
    return af;
}

static void pass(int pulses)
{
    while (pulses--) {
        event_process(pulse);
        pulse = (pulse + 1) % HOUR;
    }
}

/* The next function finds these bytes in what it does not set itself. */
static void __attribute__((noinline)) litter(void)
{
    volatile char bytes[1 << 16];
    for (size_t i = 0; i < sizeof bytes; i++) bytes[i] = 0x5a;
}

/* Something to drink or to eat, which is poisoned. */
static void consume(const char *how)
{
    char what[8] = "thing";
    bool food = !strcmp(how, "eat") || !strcmp(how, "taste");
    struct obj_data *item;

    CREATE(item, struct obj_data, 1);
    item->name = item->short_description = ss_make("thing");
    item->in_room = NOWHERE;
    item->eq_pos = -1;
    item->obj_flags.type_flag = food ? ITEM_FOOD : ITEM_DRINKCON;
    item->obj_flags.value[0] = item->obj_flags.value[1] = 100;
    item->obj_flags.value[3] = food ? 1 : DRINK_POISON | DRINK_PERM;
    obj_to_char(item, hero);
    GET_COND(hero, FULL) = GET_COND(hero, THIRST) = 5;
    if (!strcmp(how, "drink")) litter(), do_drink(hero, what, 0);
    else if (!strcmp(how, "eat")) litter(), do_eat(hero, what, 0);
    else if (!strcmp(how, "taste")) litter(), do_taste(hero, what, 0);
    else litter(), do_sip(hero, what, 0);
    if (hero->carrying) obj_from_char(hero->carrying);
}

/* The file that a save would be. */
static void save_and_read(bool login)
{
    struct obj_data *worn[MAX_WEAR];
    struct char_data *again;
    FILE *file = tmpfile();

    if (write_player(hero, file, 0)) exit(5);
    if (login) {
        /* what waited for the old one is gone, as after a new start */
        event_init();
        again = somebody("Hero");
        for (int i = 0; i < MAX_WEAR; i++)
            worn[i] = hero->equipment[i] ? unequip_char(hero, i) : 0;
        /* The two steps of a login. The second one reads the items, too, which this program has. */
        rewind(file);
        if (read_player(again, file, READ_FIRST)) exit(6);
        rewind(file);
        if (read_player(again, file, READ_SECOND & ~READ_OBJECTS)) exit(6);
        array_delete(&character_list, hero);
        char_from_room(hero);
        again->in_room = NOWHERE;
        for (int i = 0; i < MAX_WEAR; i++)
            if (worn[i]) raw_equip(again, worn[i], i);
        char_to_room(again, HERE);
        again->desc = &connection;
        hero = connection.character = again;
    }
    fclose(file);
}

/* As polymorph does it. Their own body waits in the other room meanwhile. */
static void goes_into(struct char_data *shape)
{
    shape->specials.mob_act = ACT_ISNPC;
    shape->nr = 1;
    mob_index[1].number = 1;
    char_to_room(shape, HERE);
    SwitchStuff(hero, shape);
    char_from_room(hero);
    char_to_room(hero, ELSEWHERE);
    push_character(hero, shape);
    becomes_a_shape(shape);
}

static void other_shape(void)
{
    char nothing[] = "";
    struct char_data *shape = somebody("Shape");
    struct obj_data *worn[MAX_WEAR];

    for (int i = 0; i < MAX_WEAR; i++) worn[i] = hero->equipment[i];
    goes_into(shape);
    do_return(shape, nothing, -1);
    for (int i = 0; i < MAX_WEAR; i++)
        if (worn[i]) {
            obj_from_char(worn[i]);
            raw_equip(hero, worn[i], i);
        }
}

/* ---- The answers ---- */

/* The abilities as they count. */
static void counts(struct char_data *ch)
{
    printf("counts %d %d %d %d %d %d %d %d\n", GET_STR(ch), GET_ADD(ch), GET_DEX(ch), GET_CON(ch),
           GET_INT(ch), GET_WIS(ch), GET_CHA(ch), STRENGTH_APPLY_INDEX(ch));
}

static void state(void)
{
    struct char_data *ch = hero;
    told();
    printf("state %d %d %d %d %d %d %d", ch->abilities.str, ch->abilities.str_add,
           ch->abilities.dex, ch->abilities.intel, ch->abilities.wis, ch->abilities.con,
           ch->abilities.cha);
    printf(" %d %ld %ld %ld", ch->player.sex, (long)ch->player.time.birth, (long)GET_WEIGHT(ch),
           (long)GET_HEIGHT(ch));
    printf(" %ld %ld %ld", (long)ch->points.max_mana, (long)ch->points.max_hit,
           (long)ch->points.max_move);
    printf(" %d %d %d", GET_AC(ch), ch->points.hitroll, ch->points.damroll);
    for (int i = 0; i < 5; i++) printf(" %d", ch->specials.apply_saving_throw[i]);
    printf(" %d %d %d", ch->specials.damnodice, ch->specials.damsizedice, shown_guild(ch));
    printf(" %lu %lu %u %u %u\n", (unsigned long)AFF_FLAGS(ch), (unsigned long)AFF2_FLAGS(ch),
           (unsigned)ch->immune, (unsigned)ch->M_immune, (unsigned)ch->susc);
    counts(ch);
    printf("skills");
    for (int i = 0; i < MAX_SKILLS; i++)
        if (ch->skills[i].learned) printf(" %d %d", i, (int)ch->skills[i].learned);
    printf("\nmana %d\n", other ? GET_MANA(other) : -1);
    for (struct affected_type *af = ch->affected; af; af = af->next)
        printf("effect %d %d %ld %d %ld %d %d %d %d %d\n", af->type, af->duration, af->modifier,
               af->location, af->bitvector, af->mana_cost, af->save_bonus,
               af->caster ? 1 : 0, af->expire_proc_pointer ? 1 : 0,
               (int)((af->timer.when - pulse + HOUR) % HOUR));
}

static void tables(const char *what)
{
    if (!strcmp(what, "races"))
        for (int race = -1; race <= 127; race++) {
            unsigned long bits[2];
            race_affects(race, bits);
            printf("%d %lu %lu\n", race, bits[0], bits[1]);
        }
    else if (!strcmp(what, "messages"))
        for (int i = 0; i < MAX_SKILLS; i++) {
            const char *text = spell_wear_off_msg[i];
            printf("%d ", i);
            if (!text || !*text) printf("none");
            for (; text && *text; text++) printf("%02x", (unsigned char)*text);
            putchar('\n');
        }
    else {
        for (int i = 0; i < 5; i++) printf("%d%c", BestSaveThrow(hero, i), i < 4 ? ' ' : '\n');
        const int charms[] = {7, 130, 140};
        for (int which = 0; which < 6; which++) {
            hero->M_immune = which % 2 ? IMM_CHARM : 0;
            for (int bonus = 0; bonus < 100; bonus++) {
                int free = 0;
                for (drawn = 0; drawn < 100; drawn++)
                    free += NewSkillSave(other, hero, charms[which / 2], bonus, IMM_CHARM) != 0;
                printf("%d%c", free, bonus < 99 ? ' ' : '\n');
            }
        }
        drawn = hero->M_immune = 0;
    }
}

/* The same for anybody. */
static void abilities(void)
{
    static struct char_data who;
    int kind = word();
    who.player.trust = kind == 1 ? 9 : 0;
    who.specials.mob_act = kind == 2 ? ACT_ISNPC : 0;
    who.race = word();
    who.abilities.str = word();
    who.abilities.str_add = word();
    who.abilities.dex = word();
    who.abilities.con = word();
    who.abilities.intel = word();
    who.abilities.wis = word();
    who.abilities.cha = word();
    counts(&who);
}

/* Mana and movement. The other one knows every skill, and has mana for it. */
static void energy(const char *what)
{
    char name[] = "hero";
    GET_MANA(other) = 1000;
    SET_BIT(AFF_FLAGS(other), AFF_TRUE_SIGHT); /* they strike whom they see, and it may be night */
    if (!strcmp(what, "charge")) {
        int skill = word();
        struct spell_info *ability = spell_by_number(skill);
        GET_MANA(other) = word();
        if (ability) charge_mana(other, skill, TRUE);
        printf("%d %d\n", GET_MANA(other), ability ? ability->min_usesmana : 0);
    } else if (!strcmp(what, "gouge")) {
        GET_MOVE(other) = word();
        do_gouge(other, name, 0);
        printf("%d\n", GET_MOVE(other));
    } else if (!strcmp(what, "drain")) {
        GET_MANA(hero) = word();
        GET_MANA(other) = word();
        do_drain_mana(other, name, 0);
        printf("%d %d %d\n", GET_MANA(hero), GET_MANA(other), mana_limit(other));
    } else if (!strcmp(what, "back")) {
        GET_MANA(hero) = word();
        GET_MOVE(hero) = word();
        int points = word();
        mana_back(hero, points);
        move_back(hero, points);
        printf("%d %d\n", GET_MANA(hero), mana_limit(hero));
        printf("%d %d\n", GET_MOVE(hero), move_limit(hero));
        rest_fully(hero);
        printf("%d %d\n", GET_MANA(hero), GET_MOVE(hero));
    } else {
        GET_MANA(hero) = word();
        GET_MOVE(hero) = word();
        int gain[2] = {mana_gain(hero), move_gain(hero)};
        int most[2] = {mana_limit(hero), move_limit(hero)};
        give_regens(0);
        printf("%d %d %d\n", GET_MANA(hero), gain[0], most[0]);
        printf("%d %d %d\n", GET_MOVE(hero), gain[1], most[1]);
    }
}

static void theirs(struct char_data *who)
{
    printf("%d %d %d %d ", GET_HIT(who), GET_MANA(who), GET_MOVE(who), GET_ALIGNMENT(who));
    printf("%d %d %d ", GET_COND(who, DRUNK), GET_COND(who, FULL), GET_COND(who, THIRST));
    printf("%d %d %d\n", GET_GOLD(who), who->specials.fighting == other,
           other->specials.fighting == who);
}

static void another_body(void)
{
    char nothing[] = "";
    struct char_data *shape = somebody("Shape");

    GET_HIT(hero) = word();
    hero->points.max_hit = word();
    shape->points.max_hit = word();
    hero->player.time.birth = time(0) - word() * SECS_PER_MUD_YEAR;
    GET_MANA(hero) = word();
    GET_MOVE(hero) = word();
    GET_ALIGNMENT(hero) = word();
    GET_COND(hero, DRUNK) = word();
    GET_COND(hero, FULL) = word();
    GET_COND(hero, THIRST) = word();
    GET_GOLD(hero) = word();

    goes_into(shape);
    theirs(shape);

    GET_HIT(shape) -= GET_HIT(shape) * word() / 100;
    if (word()) set_fighting(shape, other);
    if (word()) set_fighting(other, shape);
    do_return(shape, nothing, 0);
    theirs(hero);
    if (hero->specials.fighting) stop_fighting(hero);
    if (other->specials.fighting) stop_fighting(other);
}

int main(int argc, char **argv)
{
    char *request = 0;
    size_t size = 0;

    if (argc != 2 || chdir(argv[1])) return 2;
    keep_the_log();
    list_init(&descriptor_list, 0);
    array_init(&character_list, 16, 16);
    CREATE(mob_index, struct index_data, 2);
    CREATE(obj_index, struct index_data, 1);
    top_of_mobt = 1;
    clear_char(&kind);
    mob_index[1].proto = &kind;
    CREATE(zone_table, struct zone_data, 2);
    for (int i = 0; i < 2; i++) {
        rooms[i].number = HERE + i;
        room_db[HERE + i] = &rooms[i];
    }
    room_db[HOME] = &rooms[0];
    top_of_world = ELSEWHERE + 1;
    count_objects = FALSE;
    open_statlog("/dev/null");
    assign_max_race_attributes();
    assign_spell_pointers();

    while (getline(&request, &size, stdin) > 0) {
        char *what = strtok(request, " \n");
        bool table = false;
        if (!strcmp(what, "player")) begin_again(word(), false);
        else if (!strcmp(what, "monster")) {
            AFF_FLAGS(&kind) = word();
            AFF2_FLAGS(&kind) = word();
            kind.immune = word();
            kind.M_immune = word();
            kind.susc = word();
            begin_again(0, true);
        } else if (!strcmp(what, "set")) {
            char *name = strtok(0, " \n");
            set(name, word());
        } else if (!strcmp(what, "wear")) wear();
        else if (!strcmp(what, "take")) unequip_char(hero, word());
        else if (!strcmp(what, "effect")) {
            struct affected_type af = wanted();
            affect_to_char(hero, &af);
        } else if (!strcmp(what, "join")) {
            bool shorter = word(), weaker = word();
            struct affected_type af = wanted();
            affect_join(hero, &af, shorter, weaker);
        } else if (!strcmp(what, "stun")) stun_opponent(other, hero, word(), 0);
        else if (!strcmp(what, "charm") || !strcmp(what, "tame")) {
            int type = word();
            if (hero->master) stop_follower(hero);
            add_follower(hero, other, 0);
            if (type) MakeCharmed(other, hero, GetMaxLevel(other), type, 0);
            else SET_BIT(AFF_FLAGS(hero), AFF_CHARM);
        } else if (!strcmp(what, "free")) stop_follower(hero);
        else if (!strcmp(what, "end")) affect_remove(hero, effect_number(word()));
        else if (!strcmp(what, "end_type")) affect_from_char(hero, word());
        else if (!strcmp(what, "end_all")) affect_remove_all(hero);
        else if (!strcmp(what, "pulses")) pass(word());
        else if (!strcmp(what, "attack")) {
            set_fighting(hero, other);
            if (IS_AFFECTED(hero, AFF_INVISIBLE)) appear(hero);
        } else if (!strcmp(what, "peace")) stop_fighting(hero);
        else if (!strcmp(what, "fog")) spell_faerie_fog(50, other, 0, 0, 0);
        else if (!strcmp(what, "dispel")) spell_dispel_magic(word(), other, 0, hero, 0);
        else if (!strcmp(what, "start")) do_start(hero);
        else if (!strcmp(what, "shape")) other_shape();
        else if (!strcmp(what, "save")) save_and_read(false);
        else if (!strcmp(what, "login")) save_and_read(true);
        else if (!strcmp(what, "trap")) litter(), TrapSleep(hero);
        else if (!strcmp(what, "drink") || !strcmp(what, "eat") || !strcmp(what, "taste") ||
                 !strcmp(what, "sip"))
            consume(what);
        else if (!strcmp(what, "races") || !strcmp(what, "messages") || !strcmp(what, "throws"))
            table = true, tables(what);
        else if (!strcmp(what, "charge") || !strcmp(what, "gouge") || !strcmp(what, "drain") ||
                 !strcmp(what, "back") || !strcmp(what, "rest"))
            table = true, energy(what);
        else if (!strcmp(what, "abilities")) table = true, abilities();
        else if (!strcmp(what, "another")) table = true, another_body();
        else return 7;
        if (!table) state();
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
