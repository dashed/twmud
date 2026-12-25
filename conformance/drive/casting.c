/* The spells and skills as the server has them: this program is linked with the server's own
 * objects (compile::driver) and knows nothing of them itself.
 *
 * Its input is a request on each line. The answer to these two is some lines and an empty one:
 *
 *   table                every entry of spell_list that has a name: number, name, beats, lowest
 *                        position, mana, targets, modifiers, learn_rate, what use can teach at most,
 *                        whether there is a function that casts it, and the least level of each class
 *   throws               for each class, kind and level up to 125 the saving throw
 *
 * and to the others a line:
 *
 *   find NAME            the number of the spell that locate_spell finds, 0 for none
 *   seed N               the random numbers start again from here
 *   who GOD CLASSES LEVEL*11 STR INT WIS DEX CON CHA ALIGNMENT SEX RACE
 *                        a player like this is the one that the rest is about. The answer is their
 *                        six abilities as they count: each race has its limits
 *   classes              how many classes they have, whether it is one, and the best for magic
 *   skills KNOWN         if they know this much of each skill: its number, CanLearn, skill_chance,
 *                        and of skill_learn what they know then, whether they read about it, and
 *                        how many random numbers were drawn
 *   foe LEVEL STR INT WIS DEX CON CHA ARMOR WEIGHT HEIGHT RESISTS IMMUNE SUSCEPTIBLE
 *                        a monster like this is the one that the player tries something on
 *   build ARMOR WEIGHT HEIGHT
 *                        of the player
 *   contest BASE AGAINST COUNTS SKILL KNOWN WHOM
 *                        of the numbers from 1 to 100, how many let SkillChance say yes. WHOM is 0
 *                        for nobody, 1 for the monster and 2 for the player themselves
 *   rounds SKILL         CalcStunDuration, of the player against the monster
 *   save KIND OWN BONUS  ImpSaveSpell: whether they are saved, and how many numbers were drawn
 *   words SKILL          what others hear of it
 *   held                 how many bytes of memory the server has and has not given back
 *
 * The player casts, too. What a spell does is not asked here: in the place of each spell is a
 * function that notes how it was called, and does what `then` says.
 *
 *   scene ROOM           a new room with these flags, and the player in it: the last `who`
 *   be WHAT VALUE        as be() has it
 *   knows SKILL KNOWN
 *   page SKILL USES      of the book that they hold: it gets one with the first page
 *   other WHERE NAME WHAT VALUE...
 *                        somebody else, with what be_other() has. WHERE is 0 for the same room, 1
 *                        for another one
 *   thing WHERE NAME     1 carried, 2 on the floor, 3 worn on the head
 *   then WHAT            what the next spell does: `book` takes the book away
 *   cast LINE, sing LINE do_cast and do_sing. The answer is one line of JSON, with what each
 *                        character read, the spell that was called and with what, the known
 *                        percentage of it, mana, how many numbers were drawn, how long each
 *                        character waits, and the pages
 *
 *   asks COMMAND LINE    the numbers of the skills that the function of the command with this
 *                        number wants to be known before anything else
 *   able COMMAND SKILL LINE
 *                        they type this line, and the function of its command is one that asks as
 *                        all skills do: can_do, set_target if it is for somebody, then the draw,
 *                        charge_mana, and a wait of one round if it went well and of two if not.
 *                        The answer is that of cast: the spell is the skill if they could try it,
 *                        its level whether it went well, and on whom
 *
 * One cast can also be gone through in steps, for spock. The server's own function is then held in
 * the middle, and goes on when it is told to:
 *
 *   begin LINE           do_cast, until it draws for the concentration, is in the spell or has ended
 *   go N                 it goes on. If it was drawing, this is the number, from 0
 *   room FLAGS           the flags of the room
 *   drop                 the book is taken out of their hands
 *   book SKILL USES      they hold a new one with this page
 *                        The answer to begin and go is where the cast is (0 for nowhere, 1 for
 *                        drawing, 2 for in the spell), how often the spell worked, their mana, how
 *                        often the page can still be read, and what they read
 */

#define main server_main
#include "main.c"
#undef main

#include <stdint.h>
#include <ucontext.h>

#include "cmdtab.h"
#include "interpreter.h"
#include "multiclass.h"
#include "race.h"
#include "spell_util.h"
#include "spells.h"
#include "spelltab.h"
#ifdef __APPLE__
#include <malloc/malloc.h>
static size_t bytes_held(void) { return mstats().bytes_used; }
#else
#include <malloc.h>
static size_t bytes_held(void) { return mallinfo2().uordblks; }
#endif
#include "utility.h"

#ifndef __THROW
#define __THROW
#endif

int get_from_q(struct txt_q *queue, char *dest, int max);
int can_do(struct char_data *ch, int skill);
struct char_data *set_target(struct char_data *ch, char *arg, int skill);
void charge_mana(struct char_data *ch, int skill, int success);

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_casting
#define special_affect_type special_affect_type_for_casting
#define specialaffects specialaffects_for_casting
#define attack_hit_type attack_hit_type_for_casting
/* The programs of monsters for whom a spell is meant are not asked here, only whether they are told. */
static struct char_data *told_program;
static void note_program(struct char_data *mob, struct char_data *, int) { told_program = mob; }
#define mprog_spell_trigger(mob, ch, spell) note_program(mob, ch, spell)
#include "spell_parser.c"
#undef mprog_spell_trigger
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

#define number_percent second_number_percent
#include "xrand.c"
#undef number_percent

/* ---- The random numbers, as in drive/world.c ---- */

/* What the other generator gives next. If it is 0, that decides. */
static int percent_is;
int number_percent(void) { return percent_is ? percent_is : second_number_percent(); }

static uint64_t seed;
static long drawn; /* how often random() was asked */

/* ---- A cast that is held in the middle ---- */

enum Where { NOWHERE_IN_IT, DRAWING, IN_THE_SPELL };
static struct {
    bool is_on;
    Where at;
    ucontext_t cast, asker;
    char line[MAX_INPUT_LENGTH], stack[1 << 20];
    int works;
    long number; /* what is drawn next */
} held;

static void hold(Where where)
{
    held.at = where;
    swapcontext(&held.cast, &held.asker);
    held.at = NOWHERE_IN_IT;
}

long random(void) __THROW
{
    if (held.is_on) {
        long number;
        if (!drawn++ && !held.works) hold(DRAWING);
        number = held.number;
        held.number = 1000;
        return number;
    }

    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    drawn++;
    return (long)((z ^ (z >> 31)) >> 33);
}

/* ---- The tables ---- */

static void table(void)
{
    for (int i = 0; i < MAX_SPL_LIST; i++) {
        struct spell_info *spell = &spell_list[i];
        if (!spell->name) continue;
        printf("%d\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d", spell->number, spell->name, spell->beats,
               spell->minimum_position, spell->min_usesmana, spell->targets, spell->modifiers,
               spell->learn_rate, LEARNED(spell), spell->spell_pointer != 0);
        for (int c = 0; c <= MAX_LEVEL_IND; c++) printf("%c%d", c ? ' ' : '\t', spell->min_level[c]);
        putchar('\n');
    }
}

static void throws(void)
{
    for (int c = 0; c <= MAX_LEVEL_IND; c++)
        for (int kind = 0; kind < 5; kind++)
            for (int level = 0; level <= 125; level++)
                printf("%d %d %d %d\n", c, kind, level, saving_throws[c][kind][level]);
}

/* ---- Somebody ---- */

static struct descriptor_data connection;
static struct char_data hero;

static long word(void)
{
    char *w = strtok(0, " \n");
    if (!w) exit(3);
    return atol(w);
}

static bool was_told(void)
{
    char text[MAX_STRING_LENGTH];
    bool any = false;
    while (get_from_q(&connection.output, text, sizeof text)) any = true;
    return any;
}

static void who(void)
{
    hero.player.trust = word();
    hero.player.clss = word();
    for (int c = 0; c <= MAX_LEVEL_IND; c++) hero.player.level[c] = word();
    UpdateMaxLevel(&hero);
    hero.abilities.str = word();
    hero.abilities.intel = word();
    hero.abilities.wis = word();
    hero.abilities.dex = word();
    hero.abilities.con = word();
    hero.abilities.cha = word();
    hero.specials.alignment = word();
    hero.player.sex = word();
    hero.race = word();
    printf("%d %d %d %d %d %d", GET_STR(&hero), GET_INT(&hero), GET_WIS(&hero), GET_DEX(&hero),
           GET_CON(&hero), GET_CHA(&hero));
}

int CalcStunDuration(struct char_data *ch, struct char_data *victim, int skill);
static struct char_data foe;

static void new_foe(void)
{
    foe.specials.mob_act = ACT_ISNPC;
    foe.player.level[WARRIOR_LEVEL_IND] = word();
    UpdateMaxLevel(&foe);
    foe.abilities.str = word();
    foe.abilities.intel = word();
    foe.abilities.wis = word();
    foe.abilities.dex = word();
    foe.abilities.con = word();
    foe.abilities.cha = word();
    foe.points.armor = word();
    foe.player.weight = word();
    foe.player.height = word();
    foe.immune = word();
    foe.M_immune = word();
    foe.susc = word();
}

static void contest(void)
{
    int base = word(), against = word(), counts = word(), skill = word(), known = word();
    struct char_data *whom[] = {0, &foe, &hero};
    struct char_data *victim = whom[word()];
    int yes = 0;
    if (skill) hero.skills[skill].learned = known;
    for (percent_is = 1; percent_is <= 100; percent_is++)
        yes += SkillChance(&hero, victim, base, against, counts, skill);
    percent_is = 0;
    if (skill) hero.skills[skill].learned = 0;
    printf("%d", yes);
}

static void save(void)
{
    int kind = word(), own = word(), bonus = word();
    hero.specials.apply_saving_throw[kind] = own;
    bool saved = ImpSaveSpell(&hero, kind, bonus);
    hero.specials.apply_saving_throw[kind] = 0;
    printf("%d %ld", saved, drawn);
}

/* Of every skill, when this much of it is known: whether they may learn it, how well it goes, and what
 * they learn by it. */
static void skills_at(int known)
{
    for (int skill = 1; skill < MAX_SPL_LIST; skill++) {
        struct spell_info *spell = spell_by_number(skill);
        if (!spell) continue;
        drawn = 0;
        hero.skills[skill].learned = known;
        printf("%d %d %d ", skill, CanLearn(&hero, spell), skill_chance(&hero, skill));
        skill_learn(&hero, skill);
        printf("%d %d %ld ", hero.skills[skill].learned, was_told(), drawn);
        hero.skills[skill].learned = 0;
    }
}

/* ---- What they cast ---- */

enum { MOST = 8, ROOM = 3001, ELSEWHERE = 3003 };

extern struct room_data *room_db[];
extern struct zone_data *zone_table;
extern struct index_data *mob_index;
extern array_t character_list, object_list;

static int others;
static struct char_data *other[MOST];
static struct descriptor_data lines[MOST];
static struct char_data a_god;
static struct obj_data *things[4]; /* 0 is the book */
static bool takes_the_book;
/* How the spell was called. */
static struct {
    int number, level, type;
    char argument[MAX_INPUT_LENGTH];
    struct char_data *who;
    struct obj_data *what;
    char name[MAX_INPUT_LENGTH];
} called;

static void note_spell(int number, ubyte level, struct char_data *ch, char *argument, int type,
                       struct char_data *who, struct obj_data *what)
{
    if (held.is_on) {
        held.works++;
        hold(IN_THE_SPELL);
        return;
    }
    if (ch != &hero || called.number) abort();
    called.number = number;
    called.level = level;
    called.type = type;
    called.who = who;
    called.what = what;
    strcpy(called.argument, argument);
    if (what) strcpy(called.name, OBJ_NAME(what));
    if (takes_the_book && hero.equipment[HOLD]) obj_to_char(unequip_char(&hero, HOLD), &hero);
}

/* A function of its own for each spell, as none is told which it is. */
template <int N> struct From {
    static void spell(ubyte level, struct char_data *ch, char *argument, int type,
                      struct char_data *who, struct obj_data *what)
    {
        note_spell(N, level, ch, argument, type, who, what);
    }
    static void note(void)
    {
        if (spell_list[N].spell_pointer) spell_list[N].spell_pointer = spell;
        From<N + 1>::note();
    }
};
template <> struct From<MAX_SPL_LIST> { static void note(void) {} };

/* The server's list of shared texts keeps another copy for every use above 16,000, and looks through
 * all of them each time. Nothing here is given back, so a few uses are enough. */
static sstring_t *name_of(const char *text)
{
    static sstring_t *names[16];
    int i = 0;
    while (names[i] && strcmp(ss_data(names[i]), text)) i++;
    if (i == 15) abort();
    if (!names[i]) names[i] = ss_make(text);
    return names[i];
}

static struct obj_data *thing(const char *name)
{
    struct obj_data *obj;
    CREATE(obj, struct obj_data, 1);
    obj->item_number = -1;
    obj->in_room = NOWHERE;
    obj->eq_pos = -1;
    obj->obj_flags.type_flag = ITEM_OTHER;
    obj->name = name_of(name);
    obj->short_description = name_of(name);
    return obj;
}

static void new_room(int number, int flags)
{
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = number;
    rp->name = (char *)"Room";
    rp->room_flags = flags;
    room_db[number] = rp;
}

/* Nothing of the last scene is given back. */
static void scene(int flags)
{
    struct char_skill_data *skills = hero.skills;
    struct char_data whole;
    character_list.first = character_list.last = 0;
    top_of_world = ELSEWHERE + 1;
    new_room(ROOM, flags);
    new_room(ELSEWHERE, 0);
    clear_char(&whole);
    whole.player = hero.player;
    whole.abilities = hero.abilities;
    whole.race = hero.race;
    whole.specials.alignment = hero.specials.alignment;
    whole.skills = skills;
    whole.desc = &connection;
    hero = whole;
    memset(skills, 0, MAX_SKILLS * sizeof *skills);
    memset(things, 0, sizeof things);
    memset(other, 0, sizeof other);
    others = 0;
    takes_the_book = false;
    held.is_on = false;
    connection.wait = 0;
    array_insert(&character_list, &hero);
    char_to_room(&hero, ROOM);
}

static void be(const char *what, long value)
{
    if (!strcmp(what, "monster")) 
        hero.specials.mob_act |= value == 2 ? ACT_ISNPC | ACT_IMMORTAL : ACT_ISNPC;
    else if (!strcmp(what, "charmed")) {
        AFF_FLAGS(&hero) |= AFF_CHARM;
        hero.master = value < 0 ? 0 : other[value];
    }
    else if (!strcmp(what, "silenced")) AFF_FLAGS(&hero) |= value ? AFF_SILENCE : 0;
    else if (!strcmp(what, "gods")) a_god.player.trust = value, hero.orig = &a_god;
    else if (!strcmp(what, "unskilled")) hero.skills = 0;
    else if (!strcmp(what, "position")) GET_POS(&hero) = value;
    else if (!strcmp(what, "mana")) GET_MANA(&hero) = value;
    else if (!strcmp(what, "fighting")) hero.specials.fighting = other[value];
    else if (!strcmp(what, "wielding")) hero.equipment[WIELD] = value ? thing("sword") : 0;
    else if (!strcmp(what, "holding")) hero.equipment[HOLD] = value ? thing("torch") : 0;
    else exit(4);
}

static void page(int skill, int uses)
{
    int i = 0;
    if (!things[0]) {
        things[0] = thing("book");
        things[0]->obj_flags.type_flag = ITEM_SPELLBOOK;
        hero.equipment[HOLD] = things[0];
        things[0]->equipped_by = &hero;
        things[0]->eq_pos = HOLD;
    }
    while (things[0]->affected[i].location) i++;
    things[0]->affected[i].location = APPLY_BOOK_SPELL;
    things[0]->affected[i].modifier = skill;
    things[0]->obj_flags.value[i] = uses;
}

static void new_other(void)
{
    struct char_data *ch;
    int where = word();
    char *what = strtok(0, " ");

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = name_of(what);
    ch->player.short_descr = name_of(what);
    GET_RACE(ch) = RACE_HUMAN;
    GET_HIT(ch) = ch->points.max_hit = 100;
    ch->desc = &lines[others];
    lines[others].character = ch;
    lines[others].wait = 0;
    ch->specials.mob_act = ACT_ISNPC;
    other[others++] = ch;
    array_insert(&character_list, ch);
    char_to_room(ch, where ? ELSEWHERE : ROOM);
    while ((what = strtok(0, " "))) {
        long value = word();
        if (!strcmp(what, "player")) ch->specials.mob_act = 0;
        else if (!strcmp(what, "classes")) ch->player.clss = value;
        else if (!strcmp(what, "level")) ch->player.maxlevel = value;
        else if (!strcmp(what, "trust")) ch->player.trust = value;
        else if (!strcmp(what, "act")) ch->specials.mob_act |= value;
        else if (!strcmp(what, "attackers")) ch->attackers = value;
        else if (!strcmp(what, "position")) GET_POS(ch) = value;
        else exit(5);
    }
}

static void put_text(const char *text)
{
    putchar('"');
    for (; *text; text++) printf("%02x", (unsigned char)*text);
    putchar('"');
}

static void put_read(struct descriptor_data *line)
{
    char all[4 * MAX_STRING_LENGTH] = "", text[MAX_STRING_LENGTH];
    while (get_from_q(&line->output, text, sizeof text)) strcat(all, text);
    put_text(all);
}

/* 0 is the player themselves, and -1 nobody. */
static int number_of(struct char_data *ch)
{
    if (ch == &hero) return 0;
    for (int i = 0; i < others; i++)
        if (ch == other[i]) return i + 1;
    return -1;
}

/* What somebody of another class hears. */
static void say_words(int skill)
{
    static const char before[] = "Hero utters the words, '";
    char text[MAX_STRING_LENGTH];

    say_spell(&hero, spell_by_number(skill));
    if (!get_from_q(&lines[0].output, text, sizeof text)) exit(6);
    char *words = strstr(text, before);
    words += strlen(before);
    *strrchr(words, '\'') = 0;
    fputs(words, stdout);
}

static void answer(int skill)
{
    int what = -1;
    for (int i = 0; i < 4; i++)
        if (called.what && called.what == things[i]) what = i;
    printf("{\"read\":[");
    put_read(&connection);
    for (int i = 0; i < others; i++) putchar(','), put_read(&lines[i]);
    printf("],\"spell\":[%d,%d,%d,%d,%d,", called.number, called.level, called.type,
           number_of(called.who), what);
    put_text(called.name);
    putchar(',');
    put_text(called.argument);
    printf("],\"program\":%d,\"known\":%d,\"mana\":%d,\"drawn\":%ld,\"waits\":[%d",
           number_of(told_program), hero.skills ? hero.skills[skill].learned : 0, GET_MANA(&hero),
           drawn, IS_NPC(&hero) ? hero.fight_delay : connection.wait);
    for (int i = 0; i < others; i++) printf(",%d", lines[i].wait);
    printf("],\"pages\":[");
    for (int i = 0; i < 4 && things[0]; i++)
        printf("%s[%d,%d]", i ? "," : "",
               things[0]->affected[i].location ? (int)things[0]->affected[i].modifier : 0,
               things[0]->obj_flags.value[i]);
    printf("]}\n");
}

/* LINE stands behind the number of the skill that is asked about. */
static void cast(char *request, void (*how)(struct char_data *, char *, int))
{
    char line[MAX_INPUT_LENGTH];
    char *behind;
    int skill = strtol(request, &behind, 10);
    strcpy(line, behind + 1);
    memset(&called, 0, sizeof called);
    told_program = 0;
    how(&hero, line, 0);
    answer(skill);
}

/* ---- Skills ---- */

static struct command_info *command_of(int number)
{
    int i = 0;
    while (cmd_list[i].name && cmd_list[i].index != number) i++;
    if (!cmd_list[i].name) exit(7);
    return &cmd_list[i];
}

/* Whoever knows a skill and has no level for it is told so, and otherwise that they lack the
 * training. */
static void asks(int command, const char *line)
{
    char all[4 * MAX_STRING_LENGTH], text[MAX_STRING_LENGTH], argument[MAX_INPUT_LENGTH];
    struct command_info *is = command_of(command);
    memset(hero.player.level, 0, sizeof hero.player.level);
    for (int skill = 1; skill < MAX_SKILLS; skill++) {
        if (!spell_by_number(skill)) continue;
        memset(hero.skills, 0, MAX_SKILLS * sizeof *hero.skills);
        hero.skills[skill].learned = 1;
        strcpy(argument, line);
        is->command_pointer(&hero, argument, is->index);
        *all = 0;
        while (get_from_q(&connection.output, text, sizeof text)) strcat(all, text);
        if (strstr(all, "You've lost the ability")) printf("%d ", skill);
        else if (!strstr(all, "You lack the training")) exit(8);
    }
}

static int able_to;
static void only_asks(struct char_data *ch, char *argument, int)
{
    struct char_data *victim = 0;
    if (!can_do(ch, able_to)) return;
    if (spell_by_number(able_to)->targets & (TAR_CHAR_ROOM | TAR_SELF_ONLY | TAR_FIGHT_VICT)) {
        if (!(victim = set_target(ch, argument, able_to))) return;
    }
    called.number = able_to;
    called.who = victim;
    called.level = number(1, 101) <= ch->skills[able_to].learned;
    charge_mana(ch, able_to, called.level);
    WAIT_STATE(ch, called.level ? PULSE_VIOLENCE : PULSE_VIOLENCE*2);
}

static void able(char *request)
{
    char *behind;
    struct command_info *is = command_of(strtol(request, &behind, 10));
    void (*function)(struct char_data *, char *, int) = is->command_pointer;
    able_to = strtol(behind, &behind, 10);
    memset(&called, 0, sizeof called);
    told_program = 0;
    UpdateMaxLevel(&hero);
    is->command_pointer = only_asks;
    command_interpreter(&hero, behind + 1, TRUE);
    is->command_pointer = function;
    answer(able_to);
}

static void whole_cast(void)
{
    do_cast(&hero, held.line, 0);
    held.is_on = false;
}

/* It goes on, from its beginning or from where it was held. */
static void go_on(long number)
{
    held.number = held.at == DRAWING ? number : 1000; /* nothing is learned */
    swapcontext(&held.asker, &held.cast);
    printf("%d %d %d %d ", held.is_on ? held.at : 0, held.works, GET_MANA(&hero),
           things[0] && things[0]->affected[0].location ? things[0]->obj_flags.value[0] : 0);
    put_read(&connection);
}

static void begin(const char *line)
{
    strcpy(held.line, line);
    held.is_on = true;
    held.works = 0;
    drawn = 0;
    getcontext(&held.cast);
    held.cast.uc_stack.ss_sp = held.stack;
    held.cast.uc_stack.ss_size = sizeof held.stack;
    held.cast.uc_link = &held.asker;
    makecontext(&held.cast, whole_cast, 0);
    go_on(0);
}

int main(void)
{
    char *request = 0;
    size_t size = 0;

    array_init(&character_list, 64, 64);
    array_init(&object_list, 64, 64);
    CREATE(zone_table, struct zone_data, 1);
    CREATE(mob_index, struct index_data, 1);
    assign_spell_pointers();
    assign_command_pointers();
    assign_max_race_attributes();
    clear_char(&hero);
    hero.player.name = ss_make("Hero");
    hero.player.short_descr = ss_make("Hero");
    hero.desc = &connection;
    connection.character = &hero;
    CREATE(hero.skills, struct char_skill_data, MAX_SKILLS);
    struct char_skill_data *skills = hero.skills;
    From<0>::note();

    while (getline(&request, &size, stdin) > 0) {
        if (!held.is_on) drawn = 0;
        request[strcspn(request, "\n")] = 0;
        if (!strncmp(request, "find ", 5)) {
            struct spell_info *spell = locate_spell(request + 5, 0);
            printf("%d\n", spell ? spell->number : 0);
            fflush(stdout);
            continue;
        }
        if (!strncmp(request, "cast ", 5) || !strncmp(request, "sing ", 5)) {
            cast(request + 5, *request == 'c' ? do_cast : do_sing);
            hero.skills = skills;
            fflush(stdout);
            continue;
        }
        if (!strncmp(request, "able ", 5)) {
            able(request + 5);
            hero.skills = skills;
            fflush(stdout);
            continue;
        }
        if (!strncmp(request, "begin ", 6)) {
            begin(request + 6);
            putchar('\n');
            fflush(stdout);
            continue;
        }
        const char *what = strtok(request, " ");
        if (!strcmp(what, "table")) table();
        else if (!strcmp(what, "go")) go_on(word());
        else if (!strcmp(what, "throws")) throws();
        else if (!strcmp(what, "held")) printf("%zu", bytes_held());
        else if (!strcmp(what, "seed")) seed = strtoull(strtok(0, " "), 0, 10), printf("done");
        else if (!strcmp(what, "who")) who();
        else if (!strcmp(what, "classes"))
            printf("%d %d %d", HowManyClasses(&hero), IS_PURE_CLASS(&hero), BestMagicClass(&hero));
        else if (!strcmp(what, "skills")) skills_at(word());
        else if (!strcmp(what, "asks")) {
            int command = word();
            asks(command, strtok(0, ""));
        }
        else if (!strcmp(what, "save")) save();
        else if (!strcmp(what, "foe")) new_foe(), printf("done");
        else if (!strcmp(what, "build")) {
            hero.points.armor = word();
            hero.player.weight = word();
            hero.player.height = word();
            printf("done");
        } else if (!strcmp(what, "contest")) contest();
        else if (!strcmp(what, "rounds")) printf("%d", CalcStunDuration(&hero, &foe, word()));
        else if (!strcmp(what, "words")) {
            say_words(word());
        } else {
            if (!strcmp(what, "scene")) scene(word());
            else if (!strcmp(what, "be")) what = strtok(0, " "), be(what, word());
            else if (!strcmp(what, "room")) room_db[ROOM]->room_flags = word();
            else if (!strcmp(what, "drop")) obj_to_char(unequip_char(&hero, HOLD), &hero);
            else if (!strcmp(what, "book")) {
                int skill = word();
                hero.equipment[HOLD] = things[0] = 0;
                page(skill, word());
            } else if (!strcmp(what, "knows")) {
                int skill = word();
                hero.skills[skill].learned = word();
            } else if (!strcmp(what, "page")) {
                int skill = word();
                page(skill, word());
            } else if (!strcmp(what, "other")) new_other();
            else if (!strcmp(what, "thing")) {
                int where = word();
                things[where] = thing(strtok(0, " "));
                if (where == 1) obj_to_char(things[1], &hero);
                else if (where == 2) obj_to_room(things[2], ROOM);
                else equip_char(&hero, things[3], WEAR_HEAD);
            } else if (!strcmp(what, "then")) takes_the_book = true;
            else exit(2);
            printf("done");
        }
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
