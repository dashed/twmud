/* What the spells and the skills of the server do: this program is linked with the server's own
 * objects (compile::driver) and has a scene of its own in which a spell goes off, or somebody types
 * a command for a skill.
 *
 * The functions of the spells and all that they reckon with are the server's: who is around, who
 * is saved, effects, the dice, and what everybody reads. What they ask the fight and the programs
 * for is noted instead of done: who hurts whom, who turns on whom, and what a monster notices.
 * Whoever is hurt loses hit points here, and update_pos says how they lie. The dead are nowhere from
 * then on. What a spell still shows or tells of them is noted, and nobody reads it.
 *
 * Its input is a request on each line, and all but the last two are answered with "done":
 *
 *   scene SECTOR FLAGS SKY SUN DARK
 *                        a new scene. Room 1 is of this kind. Room 2 is in the same zone, and room
 *                        1000 in another one
 *   person ROOM WHAT VALUE...
 *                        somebody comes in: 0, 1 and so on. WHAT is what be() has
 *   under WHO TYPE HOURS BY ON FLAGS
 *                        they are under an effect
 *   fights WHO WHOM      they fight somebody already
 *   rides WHO WHOM       they ride somebody
 *   thing WHO PLACE NUMBER KIND FLAGS POISON
 *                        they have something: thing 0, 1 and so on. They wear it, or carry it if
 *                        PLACE is -1. NUMBER is the one of the files, or -1. POISON is its last value
 *   seed N               the random numbers start again from here
 *   may N                can_pkill, of the first one against each
 *   spell NUMBER LEVEL TYPE WHO WHAT
 *                        the first one lets out this spell, as SPELL_TYPE_* says. WHO is -1 for
 *                        nobody, and WHAT for nothing. The answer is a line for each thing that was
 *                        asked for, in order, and then how it all is:
 *                          said TEXT, as it stands in magic.c
 *                          late TEXT, the same, but for somebody dead, or about them
 *                          tell WHO TEXT, as they read it
 *                          hurt BY WHO POINTS TYPE
 *                          notices WHO CASTER SPELL
 *                          attacks WHO WHOM
 *                          strikes WHO WHOM, if they still can
 *                          hates WHO WHOM
 *                          peace WHO, whom nobody in the room fights any more
 *                          person ROOM POSITION AFFECTED MORE RESISTS IMMUNE MANA WAITS MOVES LIFE (TYPE HOURS BY ON FLAGS MANA CASTER)...
 *                          thing FLAGS POISON
 *                          charge SPELL WHOM
 *                          drawn N
 *                        and an empty line. A text is in hexadecimal
 *   types LINE           the first one types this. The answer is the same */

#define main server_main
#include "main.c"
#undef main

#include <stdarg.h>
#include <stdint.h>

#include "act.h"
#include "cmdtab.h"
#include "constants.h"
#include "events.h"
#include "fight.h"
#include "find.h"
#include "handler.h"
#include "interpreter.h"
#include "limits.h"
#include "magicutils.h"
#include "multiclass.h"
#include "modify.h"
#include "newsaves.h"
#include "opinion.h"
#include "parse.h"
#include "periodic.h"
#include "proto.h"
#include "race.h"
#include "recept.h"
#include "skills.h"
#include "spec.h"
#include "spell_events.h"
#include "spell_procs.h"
#include "spell_util.h"
#include "spells.h"
#include "spelltab.h"
#include "statistic.h"
#include "track.h"
#include "trap.h"
#include "util_str.h"
#include "utility.h"
#include "vnum.h"
#include "vnum_mob.h"

#ifndef __THROW
#define __THROW
#endif

int get_from_q(struct txt_q *queue, char *dest, int max);
int can_pkill(struct char_data *ch, struct char_data *victim);
void init_mm(void);

/* ---- The random numbers, as in drive/world.c ---- */

static uint64_t seed;
static long drawn;

long random(void) __THROW
{
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    drawn++;
    return (long)((z ^ (z >> 31)) >> 33);
}

int gettimeofday(struct timeval *now, void *) __THROW
{
    now->tv_sec = (time_t)(seed & 0x3fffffff);
    now->tv_usec = 0;
    return 0;
}

/* ---- Who is there ---- */

enum { MOST = 32, HERE = 1, NEAR = 2, FAR = 1000 };

extern struct room_data *room_db[];
extern struct zone_data *zone_table;
extern struct index_data *mob_index, *obj_index;
extern array_t character_list, object_list;
int stun_event(struct affected_type *aff, int now);

static int persons;
static struct person {
    struct char_data *ch;
    struct descriptor_data line;
    bool flees; /* to room 2, when they are hurt */
} person[MOST];

static int things;
static struct obj_data *thing[MOST];

static int number_of(struct char_data *ch)
{
    for (int i = 0; i < persons; i++)
        if (person[i].ch == ch) return i;
    return -1;
}

/* ---- What the spells ask for ---- */

static void put_text(const char *text)
{
    for (; *text; text++) printf("%02x", (unsigned char)*text);
    putchar('\n');
}

/* What everybody has read since the last time. Who came last is first. */
static void told(void)
{
    char text[MAX_STRING_LENGTH];
    for (int i = persons - 1; i >= 0; i--)
        while (get_from_q(&person[i].line.output, text, sizeof text)) {
            printf("tell %d ", i);
            put_text(text);
        }
}

/* The function of a spell has a text for somebody, or about them. False if they are dead. */
static bool said(const char *text, struct char_data *ch)
{
    bool is_there = ch->in_room != NOWHERE;
    printf(is_there ? "said " : "late ");
    put_text(text);
    return is_there;
}

void say_to_char(const char *text, struct char_data *ch)
{
    if (said(text, ch)) send_to_char(text, ch);
}

void say_to_char_formatted(const char *text, struct char_data *ch)
{
    if (said(text, ch)) send_to_char_formatted(text, ch);
}

void note_printf(struct char_data *ch, const char *format, ...)
{
    char text[MAX_STRING_LENGTH];
    va_list args;
    va_start(args, format);
    vsnprintf(text, sizeof text, format, args);
    va_end(args);
    say_to_char_formatted(text, ch);
}

int note_damage(struct char_data *ch, struct char_data *victim, int points, int type)
{
    int who = number_of(victim);
    told();
    printf("hurt %d %d %d %d\n", number_of(ch), who, points, type);
    if (victim->in_room == NOWHERE) exit(6);
    GET_HIT(victim) -= points;
    update_pos(victim);
    if (GET_POS(victim) == POSITION_DEAD) {
        /* Whom they led is on their own. What is read about that belongs to the death. */
        die_follower(victim);
        char text[MAX_STRING_LENGTH];
        for (int i = 0; i < persons; i++)
            while (get_from_q(&person[i].line.output, text, sizeof text));
        for (int i = 0; i < persons; i++)
            if (person[i].ch->specials.fighting == victim) stop_fighting(person[i].ch);
        char_from_room(victim);
        victim->in_room = NOWHERE;
        array_delete(&character_list, victim);
        victim->gone = TRUE;
        return TRUE;
    }
    if (person[who].flees) {
        person[who].flees = false;
        char_from_room(victim);
        char_to_room(victim, NEAR);
    }
    return FALSE;
}

void note_program(struct char_data *mob, struct char_data *ch, int spell)
{
    told();
    printf("notices %d %d %d\n", number_of(mob), number_of(ch), spell);
}

/* As World::start_fight in Rust: nobody fights themselves, or while they lie there dying. */
static void fights(struct char_data *ch, struct char_data *victim)
{
    if (ch->specials.fighting || ch == victim || GET_HIT(ch) < 1 ||
        GET_POS(victim) == POSITION_DEAD) return;
    ch->specials.fighting = victim;
    victim->attackers++;
    GET_POS(ch) = POSITION_FIGHTING;
}

void note_fight(struct char_data *ch, struct char_data *victim)
{
    told();
    printf("attacks %d %d\n", number_of(ch), number_of(victim));
    fights(ch, victim);
}

/* SetVictFighting, with the fight of this program. */
void note_strike(struct char_data *ch, struct char_data *victim)
{
    told();
    printf("strikes %d %d\n", number_of(victim), number_of(ch));
    if (GET_POS(victim) > POSITION_STUNNED && ch->attackers < 6) fights(victim, ch);
}

void note_hate(struct char_data *ch, struct char_data *whom)
{
    told();
    printf("hates %d %d\n", number_of(ch), number_of(whom));
}

void note_peace(struct char_data *ch, int room)
{
    told();
    printf("peace %d\n", number_of(ch));
    stop_opponents(ch, room);
}

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_spells
#define special_affect_type special_affect_type_for_spells
#define specialaffects specialaffects_for_spells
#define attack_hit_type attack_hit_type_for_spells
#define send_to_char say_to_char
#define send_to_char_formatted say_to_char_formatted
#define act(text, hidden, ch, obj, other, to) \
    (said(text, ch) ? act(text, hidden, ch, obj, other, to) : (void)0)
#define damage(ch, victim, points, type) note_damage(ch, victim, points, type)
#define mprog_spell_trigger(mob, ch, spell) note_program(mob, ch, spell)
#define set_fighting(ch, victim) note_fight(ch, victim)
#define SetVictFighting(ch, victim) note_strike(ch, victim)
#define AddHated(ch, whom) note_hate(ch, whom)
#define stop_opponents(ch, room) note_peace(ch, room)
#define cprintf(ch, ...) note_printf(ch, __VA_ARGS__)
#include "magic.c"
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_skills
#define special_affect_type special_affect_type_for_skills
#define specialaffects specialaffects_for_skills
#define attack_hit_type attack_hit_type_for_skills
#include "skills.c"
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef send_to_char
#undef send_to_char_formatted
#undef act
#undef damage
#undef mprog_spell_trigger
#undef set_fighting
#undef SetVictFighting
#undef AddHated
#undef stop_opponents
#undef cprintf

/* ---- The scene ---- */

static char *rest; /* of the request */

static bool has_word(void)
{
    rest += strspn(rest, " ");
    return *rest;
}

static long word(void)
{
    if (!has_word()) exit(3);
    return strtol(rest, &rest, 10);
}

static bool is_next(const char *what)
{
    size_t length = strlen(what);
    has_word();
    if (strncmp(rest, what, length) || (rest[length] && rest[length] != ' ')) return false;
    rest += length;
    return true;
}

static void new_room(int number, int zone, int sector, long flags)
{
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = number;
    rp->zone = zone;
    rp->name = (char *)"Room";
    rp->sector_type = sector;
    rp->room_flags = flags;
    room_db[number] = rp;
}

/* Nothing of the last scene is given back. */
static void scene(void)
{
    int sector = word();
    long flags = word();
    event_init();
    character_list.first = character_list.last = 0;
    /* Where the server puts whoever would be nowhere. */
    new_room(0, 0, SECT_INSIDE, 0);
    new_room(HERE, 0, sector, flags);
    new_room(NEAR, 0, SECT_INSIDE, 0);
    new_room(FAR, 1, SECT_INSIDE, 0);
    weather_info.sky = word();
    weather_info.sunlight = word();
    room_db[HERE]->dark = word();
    memset(person, 0, sizeof person);
    persons = things = 0;
}

static void be(struct person *one)
{
    struct char_data *ch = one->ch;
    if (is_next("monster")) ch->specials.mob_act |= word() ? ACT_ISNPC | ACT_IMMORTAL : ACT_ISNPC;
    else if (is_next("trust")) ch->player.trust = word();
    else if (is_next("class")) {
        int which = word();
        ch->player.level[which] = word();
        ch->player.clss |= 1 << which;
    }
    else if (is_next("level")) {
        /* A monster has one without the class. */
        int which = word();
        ch->player.level[which] = word();
    }
    else if (is_next("constitution")) ch->abilities.con = word();
    else if (is_next("strength")) ch->abilities.str = word();
    else if (is_next("intelligence")) ch->abilities.intel = word();
    else if (is_next("wisdom")) ch->abilities.wis = word();
    else if (is_next("dexterity")) ch->abilities.dex = word();
    else if (is_next("charisma")) ch->abilities.cha = word();
    else if (is_next("race")) ch->race = word();
    else if (is_next("alignment")) ch->specials.alignment = word();
    else if (is_next("knows")) {
        int which = word();
        ch->skills[which].learned = word();
    }
    else if (is_next("resists")) ch->immune = word();
    else if (is_next("immune")) ch->M_immune = word();
    else if (is_next("susceptible")) ch->susc = word();
    else if (is_next("save")) {
        int kind = word();
        ch->specials.apply_saving_throw[kind] = word();
    }
    else if (is_next("life")) GET_HIT(ch) = word();
    else if (is_next("flees")) one->flees = word();
    else if (is_next("colors")) { if (word()) ch->specials.flags |= PLR_COLOR; }
    else if (is_next("affected")) AFF_FLAGS(ch) = word();
    else if (is_next("more")) AFF2_FLAGS(ch) = word();
    else if (is_next("mana")) GET_MANA(ch) = word();
    else if (is_next("moves")) GET_MOVE(ch) = word();
    else if (is_next("position")) GET_POS(ch) = word();
    else if (is_next("conditions"))
        for (int kind = 0; kind < 3; kind++) ch->specials.conditions[kind] = word();
    else if (is_next("follows")) {
        /* As add_follower does, and nobody reads it. */
        struct follow_type *one;
        CREATE(one, struct follow_type, 1);
        ch->master = person[word()].ch;
        one->follower = ch;
        one->next = ch->master->followers;
        ch->master->followers = one;
    }
    else exit(4);
}

static void new_person(void)
{
    /* The same in each scene: the server keeps another copy for every use above 16,000. */
    static sstring_t *names[MOST];
    struct person *one = &person[persons];
    if (!names[persons]) {
        char name[16];
        sprintf(name, "person%d", persons);
        names[persons] = ss_make(name);
    }
    sstring_t *name = names[persons++];
    struct char_data *ch;
    int room = word();

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    one->ch = ch;
    ch->player.name = ch->player.short_descr = name;
    ch->race = RACE_HUMAN;
    ch->abilities.str = ch->abilities.dex = ch->abilities.con = 10;
    ch->abilities.intel = ch->abilities.wis = ch->abilities.cha = 10;
    ch->desc = &one->line;
    one->line.character = ch;
    CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    while (has_word()) be(one);
    UpdateMaxLevel(ch);
    UpdateMinLevel(ch);
    if (GET_HIT(ch) < 1) update_pos(ch);
    array_insert(&character_list, ch);
    char_to_room(ch, room);
}

static void under(void)
{
    struct affected_type af;
    struct char_data *ch = person[word()].ch;
    memset(&af, 0, sizeof af);
    af.type = word();
    af.duration = word();
    af.modifier = word();
    af.location = word();
    af.bitvector = word();
    affect_to_char(ch, &af);
}

static void new_thing(void)
{
    static sstring_t *names[MOST];
    struct char_data *ch = person[word()].ch;
    int place = word();
    struct obj_data *obj;
    if (!names[things]) {
        char name[16];
        sprintf(name, "thing%d", things);
        names[things] = ss_make(name);
    }
    CREATE(obj, struct obj_data, 1);
    clear_object(obj);
    obj->name = obj->short_description = names[things];
    /* A kind of its own, as the files have it. */
    obj->item_number = things;
    obj_index[things].virt = word();
    thing[things++] = obj;
    obj->obj_flags.type_flag = word();
    obj->obj_flags.extra_flags = word();
    obj->obj_flags.value[3] = word();
    if (place < 0) obj_to_char(obj, ch);
    else {
        /* Nothing else of what equip_char does is asked for. */
        ch->equipment[place] = obj;
        obj->equipped_by = ch;
        obj->eq_pos = place;
    }
}

/* ---- The spell ---- */

static void state(void)
{
    for (int i = 0; i < persons; i++) {
        struct char_data *ch = person[i].ch;
        printf("person %ld %d %lu %lu %lu %lu %d %d %d %d", (long)ch->in_room, GET_POS(ch),
               (unsigned long)AFF_FLAGS(ch), (unsigned long)AFF2_FLAGS(ch),
               (unsigned long)ch->immune, (unsigned long)ch->M_immune, GET_MANA(ch),
               IS_NPC(ch) ? (int)ch->fight_delay : (int)person[i].line.wait,
               (int)GET_MOVE(ch), GET_HIT(ch));
        for (struct affected_type *af = ch->affected; af; af = af->next)
            printf(" %d %d %ld %d %ld %d %d %d %d", af->type, af->duration, (long)af->modifier,
                   af->location, (long)af->bitvector, af->mana_cost, number_of(af->caster),
                   af->save_bonus, af->timer.proc == (event_func)stun_event);
        putchar('\n');
    }
    for (int i = 0; i < things; i++)
        printf("thing %lu %d\n", (unsigned long)thing[i]->obj_flags.extra_flags,
               thing[i]->obj_flags.value[3]);
    for (struct spevent_list *all = person[0].ch->sp_list; all; all = all->next)
        printf("charge %d %d\n", all->sp_event->type, number_of(all->sp_event->victim));
    printf("drawn %ld\n", drawn);
}

static void spell(void)
{
    int number = word(), level = word(), type = word(), who = word(), what = word();
    drawn = 0;
    spell_list[number].spell_pointer(level, person[0].ch, (char *)"", type,
                                     who < 0 ? 0 : person[who].ch, what < 0 ? 0 : thing[what]);
    told();
    state();
}

/* ---- A skill ---- */

static void types(void)
{
    drawn = 0;
    command_interpreter(person[0].ch, rest + 1, TRUE);
    told();
    state();
}

int main(void)
{
    size_t size = 0;
    char *request = 0;

    list_init(&descriptor_list, 0);
    array_init(&character_list, 64, 64);
    array_init(&object_list, 64, 64);
    CREATE(zone_table, struct zone_data, 2);
    /* No kind of monster and no kind of thing, so none can be made. */
    CREATE(mob_index, struct index_data, 1);
    CREATE(obj_index, struct index_data, MOST);
    mob_index[0].virt = obj_index[0].virt = -1;
    top_of_world = FAR + 1;
    assign_spell_pointers();
    assign_command_pointers();
    assign_max_race_attributes();

    while (getline(&request, &size, stdin) > 0) {
        request[strcspn(request, "\n")] = 0;
        rest = request;
        if (is_next("spell")) spell();
        else if (is_next("types")) types();
        else if (is_next("may")) {
            for (int i = 0; i < persons; i++)
                printf("%d ", can_pkill(person[0].ch, person[i].ch) != 0);
        } else {
            if (is_next("scene")) scene();
            else if (is_next("person")) new_person();
            else if (is_next("under")) under();
            else if (is_next("thing")) new_thing();
            else if (is_next("fights")) {
                struct char_data *ch = person[word()].ch;
                fights(ch, person[word()].ch);
            } else if (is_next("rides")) {
                struct char_data *ch = person[word()].ch;
                ch->specials.mounted_on = person[word()].ch;
                ch->specials.mounted_on->specials.ridden_by = ch;
            }
            else if (is_next("seed")) {
                seed = strtoull(rest, 0, 10);
                init_mm();
            } else exit(2);
            printf("done");
        }
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
