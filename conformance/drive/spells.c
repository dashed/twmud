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
 * Its arguments are the files of items and monsters, then the directory with the actions file.
 * Its input is a request on each line, and all before "spell" are answered with "done":
 *
 *   scene SECTOR FLAGS SKY SUN DARK SNOWS
 *                        a new scene. Room 1 is of this kind. Room 2 is in the same zone, and room
 *                        1000 in another one
 *   room NUMBER SECTOR FLAGS MOST
 *                        one of the other rooms, or the first one, is of this kind, with place for so
 *                        many. MOST counts only if the FLAGS say so
 *   gone NUMBER          there is no such room
 *   door ROOM WAY TO FLAGS KEY NAMES
 *                        an exit of this room leads there. It may have no NAMES
 *   person ROOM [named NAME] WHAT VALUE...
 *                        somebody comes in: 0, 1 and so on. WHAT is what be() has
 *   under WHO TYPE HOURS BY ON FLAGS
 *                        they are under an effect
 *   grown WHO TYPE BY ON FLAGS MANA HANDS
 *                        they have made this of their body, and it costs so much each hour. HANDS
 *                        is how they strike with them by it, a TYPE_*, or 0
 *   follows WHO WHOM     they follow somebody already
 *   fights WHO WHOM      they fight somebody already
 *   holds WHO            they hold whom they fight
 *   blows WHO MORE       they have so many blows more in their next turn
 *   rides WHO WHOM       they ride somebody
 *   hunts WHO WHOM       they hunt somebody in another room
 *   hates WHO WHOM       they have learned to hate somebody
 *   ready WHO            they have made ready for an ambush
 *   falls WHO POSITION   they lie like this, also in a fight
 *   thing PLACE WHERE NUMBER FLAGS VALUE VALUE VALUE VALUE (ON BY)x5
 *                        there is something: thing 0, 1 and so on. It is as the file has this
 *                        NUMBER, or of no kind for -1, but for what comes behind it. Of PLACE: from
 *                        0 on WHERE wears it there, at -1 they carry it, at -2 it lies in the room
 *                        WHERE, and at -3 it is in the thing WHERE
 *   program THING WHAT   it has a program that runs when somebody puts it on or takes it off: at 1 the
 *                        thing is gone then, and at 2 all that they carry lies on the floor
 *   rots THING HOW HOURS it is gone after so many hours, as a corpse of a monster, one of a player,
 *                        scraps, or what a god gave. With HOW -1 it only has them, and stays
 *   dead THING KIND      it is the corpse of a monster of this kind
 *   died WHO CLASS LEVEL EXPERIENCE
 *                        their last death has taken this from them
 *   owner THING WHO      it is the corpse of this player, or for -1 of somebody who is not in the game
 *   away LEVEL CONSTITUTION EXPERIENCE CLASS LEVEL EXPERIENCE REFUSED
 *                        that one has a save, with what their last death took behind their own, or a CLASS
 *                        of -1. If it is REFUSED, no other one can take its place
 *   left THING LEVEL WEIGHT WHAT NAME
 *                        it is what somebody of this name and level left: a corpse, a carcass or remains
 *   limit NUMBER MOST    the zones allow so many things of this kind, and there is none yet
 *   arms WHO SLOT        a monster gets as strong as it has to be, if this is a weapon
 *   unknown N            0 for all kinds, 1 for none, 2 to omit only the bottle of a druid
 *   seed N               the random numbers start again from here
 *   other_spell BY NUMBER LEVEL TYPE WHO WHAT WORDS
 *                        like spell, but somebody else casts it
 *   spell NUMBER LEVEL TYPE WHO WHAT WORDS
 *                        the first one lets out this spell, as SPELL_TYPE_* says. WHO is -1 for
 *                        nobody, and WHAT for nothing. If it is -2, it is for the WORDS that somebody
 *                        typed. The answer is a line for each thing that was asked for, in order, and
 *                        then how it all is:
 *                          said TEXT, as it stands in magic.c
 *                          late TEXT, the same, but for somebody dead, or about them
 *                          tell WHO TEXT, as they read it
 *                          aura BY WHO POINTS TYPE, before the aura chooses its words
 *                          hurt BY WHO POINTS TYPE
 *                          hits BY WHO TYPE, or misses
 *                          reaches BY WHO THING WAY ROOMS WAITS, out of the air: it lies there then
 *                          notices WHO CASTER SPELL
 *                          log TEXT, for those who run the server
 *                          attacks WHO WHOM
 *                          strikes WHO WHOM, if they still can
 *                          hates WHO WHOM
 *                          peace WHO, whom nobody in the room fights any more
 *                          saves WHO, whose file would be written now
 *                          keeps LEVEL EXPERIENCE CLASS, of who is away: CLASS is as in away
 *                          pushed WHO WAY, who tries to step through the exit
 *                          scries WHO ROOM, sees this place from afar
 *                          looks WHO, around them
 *                          trapped WHO, where everybody dies
 *                          flees WHO
 *                          says TEXT, somebody who was not in the game before
 *                          person ROOM POSITION AFFECTED MORE RESISTS IMMUNE MANA WAITS MOVES LIFE EXPERIENCE ALIGNMENT DRUNK FULL QUENCHED MOUNT LEADER NATURE ROAMS GOLD CONSTITUTION (TYPE HOURS BY ON FLAGS MANA CASTER BONUS ROUNDS FORM HANDS)...
 *                          thing PLACE WHERE BEHIND NUMBER KIND FLAGS VALUE VALUE VALUE VALUE BEAT HOURS HOW LEVEL WEIGHT WEAR COST RENT DURABILITY BULK NO_LOOT (ON BY)x5
 *                          text HEX, for its name, its two descriptions, what it does, and each two of
 *                          what else there is to read of it
 *                          for all things in the game, the oldest first. PLACE is -4 for one that is
 *                          nowhere, or was somebody's who is dead. HOW is -1 for what does not rot
 *                          built KIND LEVEL MOST_LIFE RACE SEX TO_HIT TO_DAMAGE DICE SIDES BLOWS ARMOR ABILITYx8
 *                                MOST_MANA MOST_MOVES YEARS CLASSES NAMES LOOKS
 *                          for each monster that was not in the game before. It has its line `person`
 *                          behind those of the others, and is counted on after them
 *                          handled THING WHO HOW, before its program does anything: 0 for put
 *                          on, 1 for taken off and 2 for picked up
 *                          door ROOM WAY FLAGS, of the first room, its neighbor and the far one
 *                          fights WHO WHOM, of all who fight, new monsters aside
 *                          blows WHO MORE, of all who have more or fewer in their next turn
 *                          sky SKY
 *                          charge CASTER SPELL WHOM
 *                          absorbing ON TICKS, for the first person
 *                          held SPELL DOUBLE, for each charge in order
 *                          player WHO LEVELx11 CLASS LEVEL EXPERIENCE THIEF, including what their last death took
 *                          knows WHO SKILL PERCENT, of every player who is still there
 *                          drawn N
 *                        and an empty line. A text is in hexadecimal
 *   types LINE           the first one types this. The answer is the same
 *   also_types WHO LINE  somebody else types this. The answer is the same
 *   loses_trail WHO LINE the first one gives up a trail to WHO by typing this
 *   dies WHO             a monster without items dies. The answer is the same
 *   pulses N             so many pulses pass for what goes on by itself. The answer is the same
 *   second               another pulse in the next second of the clock. The answer is the same
 *   goes_to WHO ROOM     they are in another room from now on. The answer is "done"
 *   rebuild              replace the empty field under the same number
 *   rezone               the field itself is now in the far zone
 *   returns WHO KIND     they type "return" in the body that they are in, which is of this kind of
 *                        monster. The answer is the same
 *   suffers WHO TYPE DAMAGE PKILLABLE
 *                        they were hurt so much by this, and what they have may break. The answer is
 *                        the same
 *   altars               the answer is a ROOM and a LEVEL for each temple where players of up to that
 *                        level come back from the dead
 *   goes NUMBER WHOM     the first one is a monster, and does this for somebody as its procedure has it
 *                        once do_abilities() has chosen that. The answer is the same
 *   start_hunt WHO WHOM  the first begins to look for the other
 *   marks WHO ...        one digit per player, 1 for a marked killer and 0 otherwise
 *   left_on_trail WHO   how much patience is left on their trail, or -1 for no trail
 *   turns KIND [WHO]     the first, or WHO, has a turn by the procedure that spec_assign.c has for KIND
 *                        of monster, in a round if it fights and in peace if not. The answer is the same,
 *                        and then "all 1" if it says that this was all of its turn, or "all 0"
 *   hour H               set the hour of the game
 *   arrives WHO ROOM     between turns, end the trip here
 *   delivery WHO         step of the elf, trail destination or -1, and its patience
 *   outpost              add the rooms of the captain, soldiers and orc
 *   gift WHO WORDS       an attempt to give something to Lattimore
 *   orc                  whether he has a memory, his trail and his appearance
 *   nudging              which part of NudgeNudge's turn is next
 *   loses_leader         the first one stops following somebody
 *   marked WHO YES       whether the player is marked as a killer from now on
 *   blast WHO            space for skills, classes, psionic level and blast learned
 *   sought WHO           the person at the end of their trail, or -1 for no trail
 *   lands WHO            how much a blow of theirs does that lands
 *   saves WHO WHOM SKILL BONUS AGAINST
 *                        what NewSkillSave says: 1 if WHOM is safe, and how many numbers it drew
 *   passes TYPE          an hour of the newest effect of this type on the first one is over. The
 *                        answer is the same
 *   learns WHO WHOM      a monster fights somebody with FighterMove until it knows all that this
 *                        teaches. The last line of the answer is "learned", and how well it can go
 *                        berserk, bash, disarm and kick */

#define main server_main
#include "main.c"
#undef main

#include <fcntl.h>
#include <stdarg.h>
#include <unistd.h>
#include <stdint.h>

#include "act.h"
#include "cmdtab.h"
#include "constants.h"
#include "db.random.h"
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
#include "texts.h"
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
void init_mm(void);

/* The same start as drive/clock.c and NOW. No time passes between requests. */
static const time_t start_of_scene = 1749999990;
static time_t clock_of_scene = start_of_scene;

time_t time(time_t *out) __THROW
{
    if (out) *out = clock_of_scene;
    return clock_of_scene;
}

/* ---- The random numbers, as in drive/world.c ---- */

static uint64_t seed;
static long drawn;
/* places::Lowest, for the fixed part of a kind that is already here. */
static bool lowest;

long random(void) __THROW
{
    if (lowest) return 0;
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

enum { MOST = 64, MOST_THINGS = 64, HERE = 1, NEAR = 2, FAR = 1000, LAST = 7650 };

extern struct room_data *room_db[];
extern struct zone_data *zone_table;
extern struct index_data *mob_index, *obj_index;
extern array_t character_list, object_list;
int stun_event(struct affected_type *aff, int now);

static int persons;
static struct person {
    struct char_data *ch;
    struct descriptor_data line;
    char *text; /* that they write */
    bool cannot_save; /* the first failed write stops a handover from saving the other player */
    bool flees; /* to room 2, when they are hurt */
    int shield; /* whoever hurts them first cannot act for two rounds at 1, and dies at 2 */
    bool avenged; /* whoever kills them dies first, of their last wish */
    bool frail; /* a blow is the end of them */
    /* Somebody who plays a monster has a body of their own. */
    struct char_data behind;
    struct char_data *own; /* of a player who has another shape */
} person[MOST];

/* The monsters that a spell or the ghost captain has called. */
static int comers;
static struct char_data *comer[MOST + END_ROOM - START_ROOM];

static int things;
static struct obj_data *thing[MOST_THINGS];
static int program[MOST_THINGS];

static int number_of(struct char_data *ch)
{
    for (int i = 0; i < persons; i++)
        if (person[i].ch == ch || (ch && person[i].own == ch)) return i;
    for (int i = 0; i < comers; i++)
        if (comer[i] == ch) return persons + i;
    return -1;
}

/* ---- What the spells ask for ---- */

static void put_letters(const char *text)
{
    for (; *text; text++) printf("%02x", (unsigned char)*text);
}

static void put_text(const char *text)
{
    put_letters(text);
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

/* The same of a text for `act`, with the word for its $T. */
static bool said(const char *text, struct char_data *ch, const void *word)
{
    const char *at = strstr(text, "$T");
    if (!at) return said(text, ch);
    char whole[MAX_STRING_LENGTH];
    snprintf(whole, sizeof whole, "%.*s%s%s", (int)(at - text), text, (const char *)word, at + 2);
    return said(whole, ch);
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

static void dies(struct char_data *victim)
{
    /* Whom they led is on their own. What is read about that belongs to the death. */
    die_follower(victim);
    /* As in raw_kill. */
    spevent_remove_all_char(victim);
    char text[MAX_STRING_LENGTH];
    for (int i = 0; i < persons; i++)
        while (get_from_q(&person[i].line.output, text, sizeof text));
    for (int i = 0; i < persons; i++) {
        struct char_data *ch = person[i].ch;
        if (ch->specials.fighting != victim) continue;
        /* That whoever is berserk comes to their senses belongs to the fight. */
        long rage = AFF_FLAGS(ch) & AFF_BERSERK;
        REMOVE_BIT(AFF_FLAGS(ch), AFF_BERSERK);
        stop_fighting(ch);
        SET_BIT(AFF_FLAGS(ch), rage);
    }
    /* As in extract_char. */
    stop_fighting(victim);
    if (MOUNTED(victim)) Dismount(victim, MOUNTED(victim), POSITION_STANDING);
    if (RIDDEN(victim)) Dismount(RIDDEN(victim), victim, POSITION_STANDING);
    char_from_room(victim);
    victim->in_room = NOWHERE;
    array_delete(&character_list, victim);
    victim->gone = TRUE;
}

/* They lose so many hit points. True if they are dead. */
static bool wounds(struct char_data *victim, int points)
{
    GET_HIT(victim) -= points;
    update_pos(victim);
    if (GET_POS(victim) != POSITION_DEAD) return false;
    dies(victim);
    return true;
}

#include "saves.h"
int note_save(struct char_data *ch, int, int, enum flush_save = (enum flush_save)0)
{
    /* A monster has no file. */
    if (!IS_PC(ch) && !ch->orig) return 1;
    are_written(ch);
    told();
    int who = number_of(ch);
    printf("saves %d\n", who);
    return who >= 0 && who < persons && person[who].cannot_save;
}

/* Who is not in the game, as their save has them. */
static struct {
    bool is_there, is_refused;
    int level, constitution, of, had;
    long experience, before;
} away;

static void took(struct char_data *ch, int of, int level, long experience)
{
    ch->res_info.valid = of >= 0;
    if (of < 0) return;
    ch->res_info.clss = of;
    ch->res_info.level = level;
    ch->res_info.exp = experience;
}

static struct char_data *note_load(struct char_data *, const char *name, int)
{
    struct char_data *ch;
    if (!away.is_there) return 0;
    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    ch->player.name = ch->player.short_descr = ss_make(name);
    ch->player.level[0] = away.level;
    UpdateMaxLevel(ch);
    ch->abilities.con = away.constitution;
    GET_EXP(ch) = away.experience;
    took(ch, away.of, away.had, away.before);
    ch->in_room = FAR;
    return ch;
}

static int note_unplayed(struct char_data *ch)
{
    told();
    printf("keeps %d %ld %d\n", GetMaxLevel(ch), (long)GET_EXP(ch),
           ch->res_info.valid ? ch->res_info.clss : -1);
    return away.is_refused;
}

static void runs(struct char_data *ch)
{
    struct person *one = &person[number_of(ch)];
    if (!one->flees) return;
    one->flees = false;
    char_from_room(ch);
    char_to_room(ch, NEAR);
}

/* What befalls whoever has hurt or struck somebody who still lives. */
static void befalls(struct char_data *ch, struct char_data *victim)
{
    int who = number_of(victim), shield = person[who].shield;
    person[who].shield = 0;
    if (shield == 1) WAIT_STATE(ch, PULSE_VIOLENCE * 2);
    if (shield == 2) wounds(ch, GET_HIT(ch) + 11);
    runs(victim);
}

/* The spells driver records both requests to fight.c. Here only the damage after
 * resistance and surroundings decides the words. Whole fights exercise DamageTrivia. */
int note_aura(struct char_data *ch, struct char_data *victim, int points, int type)
{
    told();
    printf("aura %d %d %d %d\n", number_of(ch), number_of(victim), points, type);
    return PreProcDam(victim, type, points) > 0;
}

int note_damage(struct char_data *ch, struct char_data *victim, int points, int type)
{
    int who = number_of(victim);
    /* As in DamCheckDeny. */
    if (ch->gone || victim->gone) return FALSE;
    told();
    printf("hurt %d %d %d %d %d\n", number_of(ch), who, points, type, (int)GET_MANA(ch));
    if (victim->in_room == NOWHERE) exit(6);
    /* As in DamDetailsOk. */
    if (ch == victim) return FALSE;
    if (points >= GET_HIT(victim) + 11 && person[who].avenged) wounds(ch, GET_HIT(ch) + 11);
    if (wounds(victim, points)) return TRUE;
    befalls(ch, victim);
    return FALSE;
}

/* DamageMessages: they may run away as they read it. */
void note_messages(struct char_data *ch, struct char_data *victim, int points, int type)
{
    told();
    printf("shown %d %d %d %d\n", number_of(ch), number_of(victim), points, type);
    runs(victim);
}

void note_hit(struct char_data *ch, struct char_data *victim, int type)
{
    if (ch->gone || victim->gone) return;
    told();
    printf("hits %d %d %d\n", number_of(ch), number_of(victim), type);
    if (!person[number_of(victim)].frail) befalls(ch, victim);
    else wounds(victim, GET_HIT(victim) + 11);
}

int note_push(struct char_data *ch, int way)
{
    told();
    printf("pushed %d %d\n", number_of(ch), way);
    return 1;
}

void note_scry(struct char_data *ch, struct room_data *there)
{
    told();
    printf("scries %d %ld\n", number_of(ch), (long)there->number);
}

void note_look(struct char_data *ch)
{
    told();
    printf("looks %d\n", number_of(ch));
}

void note_trap(struct char_data *ch)
{
    told();
    printf("trapped %d\n", number_of(ch));
}

void note_flight(struct char_data *ch)
{
    told();
    printf("flees %d\n", number_of(ch));
    runs(ch);
}

void note_words(const char *text)
{
    told();
    printf("says ");
    put_text(text);
}

void note_program(struct char_data *mob, struct char_data *ch, int spell)
{
    told();
    printf("notices %d %d %d\n", number_of(mob), number_of(ch), spell);
}

void note_log(const char *text)
{
    told();
    printf("log ");
    put_text(text);
}

static void note_line(struct char_data *ch, const char *line)
{
    told();
    printf("obeys %d ", number_of(ch));
    put_text(line);
}

static void note_debug(const char *format, ...)
{
    char text[MAX_STRING_LENGTH];
    va_list args;
    va_start(args, format);
    vsnprintf(text, sizeof text, format, args);
    va_end(args);
    note_log(text);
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

/* Whoever is gone begins no fight there either, and nobody fights them. */
void note_fight(struct char_data *ch, struct char_data *victim)
{
    if (ch->gone || victim->gone) return;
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

/* SetCharFighting */
void note_joins(struct char_data *ch, struct char_data *victim)
{
    if (GET_POS(ch) > POSITION_STUNNED && !ch->specials.fighting) note_fight(ch, victim);
}

/* hurt_oneself. What protects them from it belongs to the fight. */
void note_own_hurt(struct char_data *ch, int points, int type)
{
    told();
    printf("hurt %d %d %d %d %d\n", number_of(ch), number_of(ch), points, type, (int)GET_MANA(ch));
    wounds(ch, points);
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
    (said(text, ch, other) ? act(text, hidden, ch, obj, other, to) : (void)0)
#define damage(ch, victim, points, type) note_damage(ch, victim, points, type)
#define hit(ch, victim, type) note_hit(ch, victim, type)
#define mprog_spell_trigger(mob, ch, spell) note_program(mob, ch, spell)
#define set_fighting(ch, victim) note_fight(ch, victim)
#define SetVictFighting(ch, victim) note_strike(ch, victim)
#define SetCharFighting(ch, victim) note_joins(ch, victim)
#define DamageMessages(ch, victim, points, type) note_messages(ch, victim, points, type)
#define AddHated(ch, whom) note_hate(ch, whom)
#define stop_opponents(ch, room) note_peace(ch, room)
#define cprintf(ch, ...) note_printf(ch, __VA_ARGS__)
#define log_msg(text) note_log(text)
#define dlog note_debug
#define do_look(ch, argument, cmd) note_look(ch)
#define do_death_trap(ch) note_trap(ch)
#define do_flee(ch, argument, cmd) note_flight(ch)
#define do_say(ch, text, cmd) note_words(text)
#define LoadChar note_load
#define SaveChar note_save
#define SaveUnplayedChar note_unplayed
#include "magic.c"
#undef SaveUnplayedChar
#undef SaveChar
#undef LoadChar
#undef do_say
#undef do_flee
#undef dlog
#undef log_msg
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_skills
#define special_affect_type special_affect_type_for_skills
#define specialaffects specialaffects_for_skills
#define attack_hit_type attack_hit_type_for_skills
/* Check all brews, including a failure that still produces a bottle. */
static obj_data *bottle;
static sstring_t *labels[3];
static int held[3];

static obj_data *watch_bottle(int number, int type, int random = -2)
{
    obj_data *obj = make_object(number, type, random);
    if (!obj || number != BREW_INDEX || !(type & VIRTUAL)) return obj;
    if (bottle) exit(6);
    bottle = obj;
    labels[0] = obj->name;
    labels[1] = obj->short_description;
    labels[2] = obj->description;
    for (int i = 0; i < 3; i++)
        if (!labels[i] || ss_share(labels[i]) != labels[i]) exit(6);
    for (int i = 0; i < 3; i++) held[i] = labels[i]->ref_count;
    return obj;
}

static void check_bottle(void)
{
    if (!bottle) return;
    sstring_t *after[] = {bottle->name, bottle->short_description, bottle->description};
    for (int i = 0; i < 3; i++) {
        int wanted = held[i];
        for (int j = 0; j < 3; j++) {
            wanted -= labels[j] == labels[i];
            wanted += after[j] == labels[i];
        }
        if ((int)labels[i]->ref_count != wanted) {
            fprintf(stderr, "brew label %d has %u references, expected %d\n",
                    i, (unsigned)labels[i]->ref_count, wanted);
            exit(6);
        }
    }
    for (int i = 0; i < 3; i++) ss_free(labels[i]);
    bottle = NULL;
}

/* Keep the first real gate. One request may fail on its second end. */
static int miss_gate;
static struct char_data *for_skill(int nr, int type)
{
    if (!miss_gate || nr != VMOB_GATE_MOB || type != VIRTUAL) return make_mobile(nr, type);
    if (!--miss_gate) return NULL;
    char_data *gate = make_mobile(nr, type);
    if (!gate) exit(6);
    return gate;
}

/* Giving up a trail must release it, too. Watch only the one named below. */
static track_path *ending_trail;
static void note_end(track_path *trail)
{
    if (trail == ending_trail) ending_trail = NULL;
    path_kill(trail);
}

#define path_kill note_end
#define make_mobile for_skill
#define make_object watch_bottle
#define hurt_oneself note_own_hurt
#define DamageTrivia note_aura
/* The driver checks every table lookup made by skills.c. */
static struct checked_items {
    struct index_data &operator[](int which) const
    {
        if (which < 0 || which > top_of_objt) abort();
        return obj_index[which];
    }
} checked_items;
#define obj_index checked_items
/* What somebody is talked into can be any command. It is told, and not done. */
#define command_interpreter(ch, line, expand) note_line(ch, line)
#define MoveOne note_push
/* go_direction has decided which exit, and whether to move at all. */
static void note_walk(struct char_data *ch, int command)
{
    told();
    printf("walk %d %d\n", number_of(ch), command - 1);
}

#define do_move(ch, argument, command) note_walk(ch, command)
#define look_from_afar note_scry
#include "skills.c"
#undef look_from_afar
#undef do_move
#undef MoveOne
#undef command_interpreter
#undef make_object
#undef make_mobile
#undef obj_index
#undef path_kill
#undef DamageTrivia
#undef hurt_oneself
#undef do_death_trap
#undef do_look
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef send_to_char
#undef send_to_char_formatted
#undef act
#undef damage
#undef hit
/* What is typed goes through these two. Their texts are not those of a spell. */
#define ban_list_element ban_list_element_for_casting
#define special_affect_type special_affect_type_for_casting
#define specialaffects specialaffects_for_casting
#define attack_hit_type attack_hit_type_for_casting
#include "spell_parser.c"
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_learning
#define special_affect_type special_affect_type_for_learning
#define specialaffects specialaffects_for_learning
#define attack_hit_type attack_hit_type_for_learning
/* The server has a limits.h of its own, which hides that of the C library here. */
#ifndef ULONG_MAX
#define ULONG_MAX (~0ul)
#endif
#define SaveChar note_save
/* Its log_msg is the next one, which hears what spells.c complains of as well. */
#define log_msg log_of_the_server
void log_of_the_server(const char *text, int level = LOG_ERROR);
#include "utility.c"
#undef log_msg

static bool goes_off;

void log_msg(const char *text, int level)
{
    if (goes_off) note_log(text);
    else log_of_the_server(text, level);
}

#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_items
#define special_affect_type special_affect_type_for_items
#define specialaffects specialaffects_for_items
#define attack_hit_type attack_hit_type_for_items
#define log_msg(text) note_log(text)
#define hit(ch, victim, type) note_hit(ch, victim, type)
#include "act.other.c"
#undef hit
#undef SaveChar
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_scraps
#define special_affect_type special_affect_type_for_scraps
#define specialaffects specialaffects_for_scraps
#define attack_hit_type attack_hit_type_for_scraps
#include "scrap.c"
#undef log_msg
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef mprog_spell_trigger
#undef set_fighting
#undef SetVictFighting
#undef SetCharFighting
#undef DamageMessages
#undef AddHated
#undef stop_opponents
#undef cprintf

/* Only the oil beast can drop a thing made in an earlier turn. */
static int which_thing(struct obj_data *obj, bool made = false)
{
    for (int i = 0; i < things; i++)
        if (thing[i] == obj) return i;
    if (!made || things >= MOST_THINGS) exit(6);
    thing[things] = obj;
    return things++;
}

/* What the triggers of an item stand for here. */
static void note_handled(struct obj_data *obj, struct char_data *ch, int how)
{
    if (obj->gone || ch->gone) return;
    int which = which_thing(obj, how == 3);
    told();
    printf("handled %d %d %d\n", which, number_of(ch), how);
    if (program[which] == 1) extract_obj(obj);
    else if (program[which] == 2)
        while (ch->carrying) {
            struct obj_data *one = ch->carrying;
            obj_from_char(one);
            obj_to_room(one, ch->in_room);
        }
}

#define ban_list_element ban_list_element_for_things
#define special_affect_type special_affect_type_for_things
#define specialaffects specialaffects_for_things
#define attack_hit_type attack_hit_type_for_things
#define oprog_wear_trigger(obj, ch) note_handled(obj, ch, 0)
#define oprog_remove_trigger(obj, ch) note_handled(obj, ch, 1)
#include "act.obj2.c"
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef oprog_wear_trigger
#undef oprog_remove_trigger

/* Whether something that comes out of the air hits is asked elsewhere: `shot` in combat.c. */
static void note_reach(struct char_data *ch, struct char_data *whom, struct obj_data *obj, int way,
                       int rooms)
{
    int which = which_thing(obj);
    told();
    int delay = IS_PC(ch) ? (ch->desc ? (int)ch->desc->wait : 0) : (int)ch->fight_delay;
    printf("reaches %d %d %d %d %d %d\n", number_of(ch), number_of(whom), which, way, rooms, delay);
    obj_to_room(obj, whom->in_room);
}

#define ban_list_element ban_list_element_for_flights
#define special_affect_type special_affect_type_for_flights
#define specialaffects specialaffects_for_flights
#define attack_hit_type attack_hit_type_for_flights
#define range_hit note_reach
#define oprog_get_trigger(obj, ch) note_handled(obj, ch, 2)
#define oprog_drop_trigger(obj, ch) note_handled(obj, ch, 3)
#include "act.obj1.c"
#undef oprog_drop_trigger
#undef oprog_get_trigger
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef range_hit

/* A monster strikes in its turn, and what comes of a blow is asked elsewhere. */
#define ban_list_element ban_list_element_for_procedures
#define special_affect_type special_affect_type_for_procedures
#define specialaffects specialaffects_for_procedures
#define attack_hit_type attack_hit_type_for_procedures
#define hit(ch, victim, type) note_hit(ch, victim, type)
/* Only what the procedure itself did. The whole wound is compared in combat.c. */
static int note_eye(struct char_data *, struct char_data *victim, int)
{
    told();
    if (GET_POS(victim) != POSITION_DEAD) return FALSE;
    dies(victim);
    return TRUE;
}

#define DamageEpilog note_eye
/* The same speech boundary as magic.c above. */
#define do_say(ch, text, cmd) note_words(text)
/* Only the mayor's request here. The office story follows it west. */
#define do_move(ch, argument, command) note_walk(ch, command)
/* Keep the trapper's last words. The death itself is compared elsewhere. */
static void note_trapper_death(struct char_data *victim)
{
    told();
    dies(victim);
}
#define die(ch) note_trapper_death(ch)
#define set_fighting(ch, victim) note_fight(ch, victim)
#include "spec_mobs.c"
#undef set_fighting
#undef die
#undef do_move
#undef do_say
#undef DamageEpilog
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef hit

/* The call to do_flee is in spec_breath.c. do_breath comes from act.offensive.o. */
#define ban_list_element ban_list_element_for_breath
#define special_affect_type special_affect_type_for_breath
#define specialaffects specialaffects_for_breath
#define attack_hit_type attack_hit_type_for_breath
#define do_flee(ch, argument, cmd) note_flight(ch)
#include "spec_breath.c"
#undef do_flee
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element

#define ban_list_element ban_list_element_for_masters
#define special_affect_type special_affect_type_for_masters
#define specialaffects specialaffects_for_masters
#define attack_hit_type attack_hit_type_for_masters
#include "spec_dm.c"
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element
#undef K
#undef MIL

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

/* The same places in memory for each scene. */
static void new_room(int number, int zone, int sector, long flags)
{
    static struct room_data *kept[Trap + 1];
    struct room_data *&rp = kept[number];
    if (rp) memset(rp, 0, sizeof *rp);
    else CREATE(rp, struct room_data, 1);
    rp->number = number;
    rp->zone = zone;
    rp->name = (char *)"A room";
    rp->sector_type = sector;
    rp->room_flags = flags;
    room_db[number] = rp;
}

/* Nothing of the last scene is given back. */
/* How many kinds of things there are. */
static int kinds;
static int kinds_of_monsters;
static int hidden_bottle = -1;

static void scene(void)
{
    int sector = word();
    long flags = word();
    clock_of_scene = start_of_scene;
    event_init();
    forget_texts();
    /* The log is told to whoever is on it, and those of the last scene are gone. */
    list_init(&descriptor_list, 0);
    character_list.first = character_list.last = 0;
    object_list.first = object_list.last = 0;
    /* Where the server puts whoever would be nowhere. The world in Rust has no such room, and here no
     * magic leads to it. */
    new_room(0, 0, SECT_INSIDE, NO_TRAVEL_IN);
    for (int number = HERE; number <= 8; number++) new_room(number, 0, SECT_INSIDE, 0);
    new_room(HERE, 0, sector, flags);
    new_room(FAR, 1, SECT_INSIDE, 0);
    new_room(1414, 1, SECT_INSIDE, 0);
    new_room(1499, 1, SECT_INSIDE, 0);
    top_of_world = LAST;
    time_info.hours = 0;
    for (int number = 3001; number <= 3032; number++) new_room(number, 2, SECT_INSIDE, 0);
    static const int more[] = {3214, 7601, 7618, 7633, LAST};
    for (int number : more) new_room(number, 2, SECT_INSIDE, 0);
    weather_info.sky = word();
    weather_info.sunlight = word();
    room_db[HERE]->dark = word();
    time_info.month = word() ? 1 : 6;
    memset(person, 0, sizeof person);
    memset(program, 0, sizeof program);
    memset(&away, 0, sizeof away);
    persons = things = comers = 0;
    /* Each scene is a different world. The master of each kind
       has to read its own limits again. */
    for (dm_info *d = dm_table; d->type != dm_void; d++) d->obj_count = 0;
    if (hidden_bottle >= 0) {
        obj_index[hidden_bottle].virt = BREW_INDEX;
        hidden_bottle = -1;
    }
    top_of_objt = kinds;
    top_of_mobt = kinds_of_monsters;
    /* Each is the first of its kind again, for which there are more draws. */
    for (int kind = 0; kind <= kinds_of_monsters; kind++) {
        mob_index[kind].proto = 0;
        mob_index[kind].number = 0;
    }
}

static void set_room(void)
{
    struct room_data *rp = room_db[word()];
    rp->sector_type = word();
    rp->room_flags = word();
    rp->moblim = word();
}

static void new_door(void)
{
    static struct room_direction_data *kept[NUM_OF_DIRS * 3];
    static int next;
    struct room_direction_data *&exit = kept[next++ % (NUM_OF_DIRS * 3)];
    if (!exit) CREATE(exit, struct room_direction_data, 1);
    struct room_data *rp = room_db[word()];
    rp->dir_option[word()] = exit;
    exit->to_room = word();
    exit->exit_info = word();
    exit->key = word();
    FREE(exit->keyword);
    exit->keyword = has_word() ? strdup(rest) : 0;
}

static void be(struct person *one)
{
    struct char_data *ch = one->ch;
    if (is_next("kind")) ch->nr = real_mobile(word());
    else if (is_next("present")) {
        int kind = real_mobile(word());
        if (kind < 0) exit(2);
        ch->nr = kind;
        if (!mob_index[kind].proto) {
            lowest = true;
            mob_index[kind].proto = read_mobile(kind);
            lowest = false;
            if (!mob_index[kind].proto) exit(2);
        }
        if (word())
            ch->player.name = ss_share(((struct char_data*)mob_index[kind].proto)->player.name);
        mob_index[kind].number++;
        mob_count++;
        if (IS_SET(ch->specials.mob_act, ACT_POLYSELF)) {
            /* The shape came before the kind in the setup. Let the
               server itself adjust the count when it changes. */
            REMOVE_BIT(ch->specials.mob_act, ACT_POLYSELF);
            becomes_a_shape(ch);
        }
    }
    else if (is_next("monster")) ch->specials.mob_act |= word() ? ACT_ISNPC | ACT_IMMORTAL : ACT_ISNPC;
    else if (is_next("ways")) ch->specials.mob_act |= word();
    else if (is_next("trust")) ch->player.trust = word();
    else if (is_next("shape")) {
        /* The own body of a player who has this one is nowhere. */
        CREATE(ch->orig, struct char_data, 1);
        clear_char(ch->orig);
        SpaceForSkills(ch->orig);
        ch->orig->in_room = NOWHERE;
        ch->orig->curr = ch;
        ch->specials.mob_act |= ACT_ISNPC | ACT_POLYSELF;
        ch->player.time.birth = time(0);   /* as every monster that is made */
    }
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
    else if (is_next("weight")) ch->player.weight = word();
    else if (is_next("height")) ch->player.height = word();
    else if (is_next("armor")) ch->points.armor = word();
    else if (is_next("race")) ch->race = word();
    else if (is_next("alignment")) ch->specials.alignment = word();
    else if (is_next("knows")) {
        int which = word();
        learns(ch, which, word());
    }
    else if (is_next("untaught")) { if (word()) { FREE(ch->skills); ch->skills = 0; } }
    else if (is_next("resists")) ch->immune = word();
    else if (is_next("immune")) ch->M_immune = word();
    else if (is_next("susceptible")) ch->susc = word();
    else if (is_next("save")) {
        int kind = word();
        ch->specials.apply_saving_throw[kind] = word();
    }
    else if (is_next("life")) GET_HIT(ch) = word();
    else if (is_next("most")) {
        ch->points.max_hit = word();
        ch->points.max_mana = word();
        ch->points.max_move = word();
    }
    else if (is_next("experience")) GET_EXP(ch) = word();
    else if (is_next("sex")) ch->player.sex = word();
    else if (is_next("flees")) one->flees = word();
    else if (is_next("shield")) one->shield = word();
    else if (is_next("dice")) ch->specials.damnodice = word();
    else if (is_next("sides")) ch->specials.damsizedice = word();
    else if (is_next("bonus")) ch->points.damroll = word();
    else if (is_next("avenged")) one->avenged = word();
    else if (is_next("frail")) one->frail = word();
    else if (is_next("cannot_save")) one->cannot_save = true;
    else if (is_next("gold")) GET_GOLD(ch) = word();
    else if (is_next("writes")) { if (word()) begin_text(ch->desc, &one->text, 80); }
    else if (is_next("away")) { if (word()) ch->desc = 0; }
    else if (is_next("kills")) { if (word()) ch->specials.flags |= PLR_PKILLER; }
    else if (is_next("colors")) { if (word()) ch->specials.flags |= PLR_COLOR; }
    else if (is_next("affected")) AFF_FLAGS(ch) = word();
    else if (is_next("more")) AFF2_FLAGS(ch) = word();
    else if (is_next("home")) GET_HOME(ch) = word();
    else if (is_next("chosen")) ch->specials.flags |= word();
    else if (is_next("nature")) ch->specials.mob_act |= word();
    else if (is_next("mana")) GET_MANA(ch) = word();
    else if (is_next("moves")) GET_MOVE(ch) = word();
    else if (is_next("position")) GET_POS(ch) = word();
    else if (is_next("conditions"))
        for (int kind = 0; kind < 3; kind++) ch->specials.conditions[kind] = word();
    else exit(4);
}

/* What is theirs is with the shape. All else of their own body is as the shape has it here. */
static void waits(struct person *one)
{
    struct char_data *ch = one->ch, *own = ch->orig;
    char name[16];
    sprintf(name, "behind%d", (int)(one - person));
    one->own = own;
    own->player = ch->player;
    own->player.name = own->player.short_descr = ss_make(name);
    own->player.time.birth = 0;
    own->abilities = ch->abilities;
    own->points = ch->points;
    own->race = ch->race;
    GET_POS(own) = GET_POS(ch);
    if (ch->skills) memcpy(own->skills, ch->skills, MAX_SKILLS * sizeof *ch->skills);
}

static void new_person(void)
{
    struct person *one = &person[persons];
    char name[32], behind[32], shape[64];
    int room = word();
    if (is_next("named")) {
        int length;
        if (sscanf(rest, " %19[a-z]%n", name, &length) != 1) exit(3);
        rest += length;
    } else sprintf(name, "person%d", persons);
    sprintf(behind, "behind%d", persons);
    sprintf(shape, "beast %s %s", name, behind);
    persons++;
    struct char_data *ch;

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    one->ch = ch;
    ch->player.name = ch->player.short_descr = ss_make(name);
    ch->race = RACE_HUMAN;
    ch->abilities.str = ch->abilities.dex = ch->abilities.con = 10;
    ch->abilities.intel = ch->abilities.wis = ch->abilities.cha = 10;
    ch->desc = &one->line;
    one->line.character = ch;
    CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    ch->specials.flags = PLR_ECHO; /* as everybody who is made */
    while (has_word()) be(one);
    /* A player's own body also has what its race gives. A monster, including
       a shape, takes its permanent flags from its record instead. */
    if (!IS_NPC(ch)) {
        unsigned long bits[2];
        race_affects(GET_RACE(ch), bits);
        SET_BIT(AFF_FLAGS(ch), bits[0]);
        SET_BIT(AFF2_FLAGS(ch), bits[1]);
    }
    if (ch->desc) list_push(&descriptor_list, &one->line.link);
    UpdateMaxLevel(ch);
    UpdateMinLevel(ch);
    if (ch->orig) {
        waits(one);
        ch->player.trust = 0;   /* a god has none in another shape */
        /* As spell_polymorph has it: whoever looks for the player finds the shape, too. */
        ch->player.name = ss_make(shape);
    }
    else if (IS_NPC(ch) && ch->desc) {
        /* Somebody has to be in it: a god, whose own body is nowhere. */
        ch->orig = &one->behind;
        ch->orig->player.name = ch->orig->player.short_descr = ss_make(behind);
        ch->orig->player.trust = 9;
        ch->orig->player.level[0] = 1;
    }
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

/* The preparation in do_group_attack. */
static void ready(struct char_data *ch)
{
    struct spevent_type *se = spevent_new();
    se->type = SKILL_GROUP_ATTACK;
    se->caster = ch;
    spevent_depend_char(se, ch);
    spevent_wait_for_others(se, real_roomp(ch->in_room));
}

static void grown(void)
{
    struct affected_type af;
    struct char_data *ch = person[word()].ch;
    memset(&af, 0, sizeof af);
    af.type = word();
    af.modifier = word();
    af.location = word();
    af.bitvector = word();
    af.mana_cost = word();
    af.caster = ch;
    af.expire_proc_pointer = af.type == SKILL_LIMB ? do_limb : af.type == SKILL_FORM ? do_form
        : af.type == SKILL_PLATE ? do_plate : do_chameleon;
    affect_to_char(ch, &af);
    ch->affected->bare_hands = word();
}

enum { CARRIED = -1, ON_THE_FLOOR = -2, INSIDE = -3, NOWHERE_AT_ALL = -4 };

/* A monster gets as strong as it has to be for a weapon, as raw_equip has it. */
static void arms(void)
{
    struct char_data *ch = person[word()].ch;
    struct obj_data *obj = ch->equipment[word()];
    if (GET_ITEM_TYPE(obj) == ITEM_WEAPON) GiveMinStrToWield(obj, ch);
}

/* The same builder that reads an item from a save in db.player.c. */
struct obj_data *object_from_data(struct char_data *ch, struct obj_data *tmpl);

static void new_thing(void)
{
    int place = word(), where = word(), number = word();
    struct obj_data *obj;
    if (number < 0) {
        CREATE(obj, struct obj_data, 1);
        clear_object(obj);
        obj->name = ss_make("something");
        obj->short_description = ss_make("something");
        obj->item_number = -1;
        enter_object(obj);
    } else if (real_object(number) < 0) {
        struct obj_data saved;
        clear_object(&saved);
        saved.item_number = number;
        saved.name = ss_make("something");
        saved.short_description = ss_make("something");
        obj = object_from_data(NULL, &saved);
        if (obj->item_number != -1 || obj->saved_number != number) abort();
    } else obj = make_object(number, VIRTUAL | NORAND | NO_TURN);
    thing[things++] = obj;
    obj->obj_flags.extra_flags = word();
    for (int i = 0; i < 4; i++) obj->obj_flags.value[i] = word();
    /* Nothing in the game writes what is in a cup without this. */
    weigh_drinkcon(obj);
    for (int i = 0; i < MAX_OBJ_AFFECT; i++) {
        obj->affected[i].location = word();
        obj->affected[i].modifier = word();
    }
    if (place == CARRIED) obj_to_char(obj, person[where].ch);
    else if (place == ON_THE_FLOOR) obj_to_room(obj, where);
    else if (place == INSIDE) obj_to_obj(obj, thing[where]);
    else {
        /* Nothing else of what equip_char does is asked for. */
        person[where].ch->equipment[place] = obj;
        obj->equipped_by = person[where].ch;
        obj->eq_pos = place;
    }
}

int corpse_timer(object_event *event, long now);
int pc_corpse_timer(object_event *event, long now);
int scraps_timer(object_event *event, long now);
int reimb_timer(object_event *event, long now);

static const event_func rotting[] = {(event_func)corpse_timer, (event_func)pc_corpse_timer,
                                     (event_func)scraps_timer, (event_func)reimb_timer};

/* As make_corpse, scrap and do_reimb ask for it, which all have it in a function of their own. */
static void rots(void)
{
    struct obj_data *obj = thing[word()];
    int how = word();
    object_event *event;
    char name[] = "rots";

    obj->obj_flags.timer = word();
    if (how < 0) return;
    CREATE(event, object_event, 1);
    event->object = obj;
    obj->corpse_timer = event_queue_pulse((event_t *)event, pulse, rotting[how], name);
}

static int how_it_rots(struct obj_data *obj)
{
    int how = obj->corpse_timer ? 3 : -1;
    while (how >= 0 && obj->corpse_timer->proc != rotting[how]) how--;
    return how;
}

static void dead(void)
{
    struct obj_data *obj = thing[word()];
    obj->char_vnum = word();
}

static void died(void)
{
    struct char_data *ch = person[word()].ch;
    int of = word(), level = word();
    took(ch->orig ? ch->orig : ch, of, level, word());
}

static void owner(void)
{
    struct obj_data *obj = thing[word()];
    int who = word();
    obj->char_name = ss_make(who < 0 ? "away" : GET_REAL_NAME(person[who].ch));
}

static void is_away(void)
{
    away.is_there = true;
    away.level = word();
    away.constitution = word();
    away.experience = word();
    away.of = word();
    away.had = word();
    away.before = word();
    away.is_refused = word();
}

/* As make_corpse calls it. */
static void left(void)
{
    struct obj_data *obj = thing[word()];
    char what[20], name[80], text[120];
    int length;

    obj->obj_flags.sample_level = word();
    weight_change_object(obj, word() - obj->obj_flags.weight);
    if (sscanf(rest, "%19s %79s%n", what, name, &length) != 2) exit(3);
    rest += length;
    obj->char_name = ss_make(name);
    sprintf(text, "%s %s", what, name);
    obj->name = ss_make(text);
    sprintf(text, "the %s of %s", what, name);
    obj->short_description = ss_make(text);
}

static void limit(void)
{
    struct index_data *kind = &obj_index[real_object(word())];
    kind->limit = word();
    kind->number = 0;
}

/* ---- The spell ---- */

static void put_line_of(const char *text)
{
    printf("text ");
    put_text(text ? text : "");
}

static void state(void)
{
    struct char_data *ch;
    /* A turn after a spell can have taken away somebody the spell called. */
    comers = 0;
    AITER_F(each, ch, struct char_data *, &character_list)
        if (number_of(ch) < 0) {
            if (comers >= MOST + END_ROOM - START_ROOM) exit(5);
            comer[comers++] = ch;
        }
    END_AITER(each)
    for (int i = 0; i < persons + comers; i++) {
        ch = i < persons ? person[i].ch : comer[i - persons];
        printf("person %ld %d %lu %lu %lu %lu %d %d %d %d %ld %d %d %d %d %d %d %d %d %d %d",
               (long)ch->in_room, GET_POS(ch),
               (unsigned long)AFF_FLAGS(ch), (unsigned long)AFF2_FLAGS(ch),
               (unsigned long)ch->immune, (unsigned long)ch->M_immune, GET_MANA(ch),
               IS_PC(ch) ? (ch->desc ? (int)ch->desc->wait : 0) : (int)ch->fight_delay,
               (int)GET_MOVE(ch), GET_HIT(ch), (long)GET_EXP(ch), GET_ALIGNMENT(ch),
               ch->specials.conditions[0], ch->specials.conditions[1],
               ch->specials.conditions[2], number_of(ch->specials.mounted_on),
               number_of(ch->master),
               (int)(ch->specials.mob_act & (ACT_AGGRESSIVE | ACT_META_AGG | ACT_SENTINEL | ACT_GUARDIAN)),
               IS_NPC(ch) && IS_SET(ch->specials.mob_act, ACT_ROAM) != 0,
               ch->curr ? 0 : GET_GOLD(ch),   /* the shape has it, and brings it back */
               (int)ch->abilities.con);
        for (struct affected_type *af = ch->affected; af; af = af->next)
            printf(" %d %d %ld %d %ld %d %d %d %d %d %d", af->type, af->duration,
                   (long)af->modifier, af->location, (long)af->bitvector, af->mana_cost,
                   number_of(af->caster), af->save_bonus,
                   af->timer.proc == (event_func)stun_event, af->expire_proc_pointer != 0,
                   af->bare_hands);
        putchar('\n');
    }
    for (int i = 0; i < persons; i++) {
        struct char_data *whom = person[i].ch->specials.fighting;
        /* Whom the dead fought is not asked. */
        if (whom && !person[i].ch->gone) printf("fights %d %d\n", i, number_of(whom));
    }
    for (int i = 0; i < persons; i++) {
        struct char_data *whom = person[i].ch->specials.binding;
        if (!whom) continue;
        if (whom->specials.binded_by != person[i].ch) exit(6);
        printf("holds %d %d\n", i, number_of(whom));
    }
    for (int i = 0; i < persons; i++)
        if (person[i].ch->specials.bonus_attks && !person[i].ch->gone)
            printf("blows %d %d\n", i, person[i].ch->specials.bonus_attks);
    struct obj_data *obj;
    AITER_F(each, obj, struct obj_data *, &object_list) {
        struct char_data *owner = obj->carried_by ? obj->carried_by : obj->equipped_by;
        bool is_new = true;
        for (int i = 0; i < things; i++) is_new &= thing[i] != obj;
        /* What the dead have made is gone with them in the game. */
        if (is_new && owner && owner->in_room == NOWHERE) continue;
        int place = NOWHERE_AT_ALL, where = -1;
        /* What becomes of the things of the dead is not asked. */
        if (owner && owner->in_room != NOWHERE)
            place = obj->carried_by ? CARRIED : obj->eq_pos, where = number_of(owner);
        else if (obj->in_obj) {
            place = INSIDE;
            for (int i = 0; i < things; i++)
                if (thing[i] == obj->in_obj) where = i;
        } else if (obj->in_room != NOWHERE) place = ON_THE_FLOOR, where = obj->in_room;
        int behind = 0;
        if (place == CARRIED)
            for (struct obj_data *one = owner->carrying; one != obj; one = one->next_content)
                behind++;
        printf("thing %d %d %d %d %d %lu", place, where, behind,
               obj->item_number < 0 ? obj->saved_number : obj_index[obj->item_number].virt,
               obj->obj_flags.type_flag, (unsigned long)obj->obj_flags.extra_flags);
        for (int i = 0; i < 4; i++) printf(" %d", obj->obj_flags.value[i]);
        printf(" %d %d %d %ld", obj->obj_flags.tick, (int)obj->obj_flags.timer, how_it_rots(obj),
               (long)obj->obj_flags.level);
        printf(" %d %d %d %d %ld %ld %d", GET_OBJ_WEIGHT(obj), obj->obj_flags.wear_flags,
               obj->obj_flags.cost, obj->obj_flags.cost_per_day, (long)obj->obj_flags.durability,
               (long)obj->obj_flags.encumbrance, obj->obj_flags.no_loot);
        for (int i = 0; i < MAX_OBJ_AFFECT; i++)
            printf(" %d %ld", obj->affected[i].location, (long)obj->affected[i].modifier);
        putchar('\n');
        sstring_t *const texts[] = {obj->name, obj->short_description, obj->description,
                                    obj->action_description};
        for (sstring_t *text : texts) put_line_of(text ? ss_data(text) : 0);
        for (struct extra_descr_data *one = obj->ex_description; one; one = one->next) {
            put_line_of(one->keyword);
            put_line_of(one->description);
        }
    }
    END_AITER(each)
    for (int i = 0; i < comers; i++) {
        ch = comer[i];
        printf("built %d %d %d %d %d %d %d %d %d %d %d", mob_index[ch->nr].virt, GetMaxLevel(ch),
               ch->points.max_hit, GET_RACE(ch), GET_SEX(ch), ch->points.hitroll,
               ch->points.damroll, ch->specials.damnodice, ch->specials.damsizedice,
               (int)ch->mult_att, GET_AC(ch));
        printf(" %d %d %d %d %d %d %d %d ", GET_STR(ch), GET_ADD(ch), GET_DEX(ch), GET_CON(ch),
               GET_INT(ch), GET_WIS(ch), GET_CHA(ch), STRENGTH_APPLY_INDEX(ch));
        printf("%d %d %d ", ch->points.max_mana, ch->points.max_move,
               (int)((time(0) - ch->player.time.birth) / SECS_PER_MUD_YEAR));
        printf("%d ", (int)GET_CLASS(ch));
        put_letters(ss_data(ch->player.name));
        putchar(' ');
        put_text(ch->player.long_descr ? ss_data(ch->player.long_descr) : "");
    }
    static const int places[] = {HERE, NEAR, FAR};
    for (int i = 0; i < 3; i++)
        for (int way = 0; way < NUM_OF_DIRS; way++) {
            struct room_direction_data *exit = room_db[places[i]]->dir_option[way];
            if (exit) printf("door %d %d %d\n", places[i], way, exit->exit_info);
        }
    printf("sky %d\n", weather_info.sky);
    for (int i = 0; i < persons; i++) {
        struct char_data *caster = person[i].ch;
        if (caster->gone && caster->sp_list) exit(6);
        if (caster->in_room == NOWHERE) continue;
        for (spevent_list *all = caster->sp_list; all; all = all->next) {
            spevent_type *event = all->sp_event;
            int spell = event->type;
            if (spell == SKILL_GROUP_ATTACK || spell == SKILL_PROBE) continue;
            if (!event->is_pulse && spell != SKILL_PULSE) {
                printf("charge %d %d %d\n", i, spell, number_of(event->victim));
                continue;
            }
            if (i) continue;
            printf("rite %d\n", spell);
            if (spell == SKILL_CHARGE_ELEMENTS) {
                charge_elements_extra *monk = (charge_elements_extra *)event->extra;
                printf("absorbing %d %d\n", monk->on, monk->tics);
                for (int n = 0; n < monk->num_charges; n++)
                    printf("held %d %d\n", monk->charge[n].num, monk->charge[n].str == 2);
            }
        }
    }
    for (int i = 0; i < persons; i++) {
        if (person[i].ch->in_room != NOWHERE && spevent_on_char(person[i].ch, SKILL_GROUP_ATTACK))
            printf("ready %d\n", i);
        struct spevent_list *first, *next;
        SPEVENT_CHECK_CHAR(first, next, person[i].ch, SKILL_PROBE) {
            SPEVENT_CAST(first, next, person[i].ch, SKILL_PROBE);
            printf("probe %d %d\n", i, number_of(first->sp_event->victim));
        }
        if (person[i].ch->in_room == NOWHERE || IS_NPC(person[i].ch)) continue;
        printf("player %d", i);
        for (int which = 0; which <= MAX_LEVEL_IND; which++)
            printf(" %d", GET_LEVEL(person[i].ch, which));
        bool has_died = person[i].ch->res_info.valid;
        printf(" %d %d %ld %d\n", has_died ? person[i].ch->res_info.clss : -1,
               has_died ? person[i].ch->res_info.level : 0,
               has_died ? (long)person[i].ch->res_info.exp : 0,
               IS_SET(person[i].ch->specials.flags, PLR_THIEF) != 0);
        for (int skill = 0; skill < MAX_SKILLS; skill++) {
            int percent = person[i].ch->skills[skill].learned;
            if (percent) printf("knows %d %d %d\n", i, skill, percent);
        }
    }
    printf("drawn %ld\n", drawn);
}

/* A connection has another player in the same storage. Aiming at the old one
   gives no second claim on their successor. The casters still have the energy. */
static void replaces_target(void)
{
    char_data first, second, body;
    clear_char(&first);
    clear_char(&second);
    clear_char(&body);
    add_charge_spell(&first, &body, SPELL_ACID_BLAST);
    add_charge_spell(&second, &body, SPELL_ACID_BLAST);
    add_charge_spell(&second, &body, SPELL_FROST_CLOUD);
    spevent_remove_all_char(&first);
    empty_char(&body);
    clear_char(&body);
    spevent_list *charges = second.sp_list;
    if (!charges || charges->sp_event->victim || !charges->next ||
        charges->next->sp_event->victim) exit(6);
    spevent_remove_all_char(&second);
}

static void spell(int by = 0)
{
    int number = word(), level = word(), type = word(), who = word(), what = word();
    struct obj_data *obj = what < 0 ? 0 : thing[what];
    if (what == -2 && IS_SET(spell_list[number].targets, TAR_NAME)) {
        /* As do_cast has it. */
        CREATE(obj, struct obj_data, 1);
        obj->name = ss_make(rest + 1);
    }
    drawn = 0;
    /* Whoever is told of the weather. */
    list_init(&descriptor_list, 0);
    for (int i = 0; i < persons; i++)
        if (person[i].ch->desc) list_insert(&descriptor_list, &person[i].line.link);
    goes_off = true;
    spell_list[number].spell_pointer(level, person[by].ch, what == -2 ? rest : (char *)"", type,
                                     who < 0 ? 0 : person[who].ch, obj);
    goes_off = false;
    told();
    state();
}

/* ---- A skill ---- */

/* The own body of whoever types in a shape waits where the server puts it. What the shape has cast is from its
 * player afterwards, whom the server looks for in the list. */
static void who_is_behind(struct person *one)
{
    if (!one->own) return;
    array_insert(&character_list, one->own);
    char_to_room(one->own, 3);
}

static void comes_home(struct person *one)
{
    if (one->own && one->ch->orig != one->own) one->ch = one->own;
}

static void types(int who)
{
    drawn = 0;
    goes_off = true;
    who_is_behind(&person[who]);
    typed_line(person[who].ch, rest + 1);
    check_bottle();
    comes_home(&person[who]);
    goes_off = false;
    told();
    state();
}

static void pulses(bool second)
{
    drawn = 0;
    goes_off = true;
    if (second) clock_of_scene++;
    for (int n = second ? 1 : word(); n > 0; n--) {
        pulse = (pulse + 1) % PULSE_PER_MUD_HOUR;
        event_process(pulse);
    }
    goes_off = false;
    told();
    state();
}

static void goes_to(void)
{
    struct char_data *ch = person[word()].ch;
    char_from_room(ch);
    char_to_room(ch, word());
}

/* Only this empty field, between two beats. Reuse its number and even
 * its address, after the server has detached the spell. */
static void rebuild_field(void)
{
    struct room_data *room = room_db[HERE];
    if (!room || room->people || room->contents || !room->sp_list) abort();
    spevent_remove_all_room(room);
    if (room->sp_list) abort();
    new_room(HERE, room->zone, room->sector_type, room->room_flags);
}

static void returns(void)
{
    struct person *one = &person[word()];
    int kind = real_mobile(word());
    one->ch->nr = MAX(0, kind);
    drawn = 0;
    who_is_behind(one);
    do_return(one->ch, (char *)"", 204);
    comes_home(one);
    told();
    state();
}

static void suffers(void)
{
    struct char_data *ch = person[word()].ch;
    int type = word(), points = word();
    drawn = 0;
    PKILLABLE = word();
    goes_off = true;
    DamageStuff(ch, type, points);
    goes_off = false;
    PKILLABLE = 0;
    told();
    state();
}

static void passes(void)
{
    struct affected_type *af = person[word()].ch->affected;
    int type = word(), by, is_a_stun;
    while (af->type != type) af = af->next;
    if ((by = word()) >= 0) af->caster = person[by].ch;
    af->save_bonus = word();
    is_a_stun = word();
    drawn = 0;
    (is_a_stun ? stun_event : affect_event)(af, pulse);
    told();
    state();
}

/* What a monster does that has chosen a spell or a skill: the functions of engprecall.c. */
/* As in spec_assign.c. */
struct special_proc_entry
{
    int vnum;
    spec_proc_func proc;
};
extern struct special_proc_entry mob_specials[];

static const int fighter_skills[] = {SKILL_BERSERK, SKILL_BASH, SKILL_DISARM, SKILL_KICK};

static struct char_data *the_orc(void)
{
    if (!persons || person[0].ch->nr < 0 ||
        mob_index[person[0].ch->nr].virt != 21141) exit(3);
    return person[0].ch;
}

static void gift(void)
{
    struct char_data *orc = the_orc();
    int from = word();
    if (from <= 0 || from >= persons || person[from].ch->in_room != orc->in_room) exit(3);
    drawn = 0;
    goes_off = true;
    int taken = lattimore(orc, person[from].ch, 72, rest, SPEC_CMD);
    goes_off = false;
    told();
    state();
    printf("all %d\n", taken != 0);
}

static void turns(void)
{
    int kind = word();
    int actor = has_word() ? word() : 0;
    if (actor < 0 || actor >= persons) exit(3);
    struct char_data *ch = person[actor].ch;
    spec_proc_func procedure = 0;

    /* As assign_mobiles has it, the last one counts. */
    for (struct special_proc_entry *one = mob_specials; one->vnum; one++)
        if (one->vnum == kind) procedure = one->proc;
    if (!procedure) exit(5);
    /* These procedures read the virtual number from the actor itself. */
    if (procedure == dungeon_master || procedure == blocker) {
        int last = top_of_mobt;
        top_of_mobt = kinds_of_monsters;
        ch->nr = real_mobile(kind);
        top_of_mobt = last;
        if (ch->nr < 0) exit(5);
    }
    drawn = 0;
    goes_off = true;
    bool fights = ch->specials.fighting != 0;
    int is_all = procedure(ch, 0, 0, (char *)"", fights ? SPEC_FIGHT : SPEC_IDLE);
    /* mobile_activity in mobact.c. An idle monster that leaves,
       like Golgar fading away, has had its whole turn. */
    if (!fights && ch->gone) is_all = TRUE;
    goes_off = false;
    told();
    state();
    /* The lesson stays even if the attempt fails or uses a different skill. */
    if (!ch->gone) {
        if (procedure == cityguard)
            printf("knows %d %d %d\n", number_of(ch), SKILL_RESCUE, has_learned(ch, SKILL_RESCUE));
        if (procedure == flame || procedure == jabberwocky)
            for (int skill : fighter_skills)
                printf("knows %d %d %d\n", number_of(ch), skill, has_learned(ch, skill));
    }
    printf("all %d\n", is_all != 0);
}

static void goes(void)
{
    int number = word();
    struct char_data *whom = person[word()].ch;

    drawn = 0;
    goes_off = true;
    spell_list[number].pre_call_pointer(person[0].ch, whom);
    goes_off = false;
    told();
    state();
}

static void learns(void)
{
    struct char_data *ch = person[word()].ch, *whom = person[word()].ch;
    bool knows_all = false;

    for (int turns = 0; turns < 2000 && !knows_all; turns++) {
        GET_HIT(ch) = GET_HIT(whom) = 30000;
        GET_POS(ch) = GET_POS(whom) = POSITION_STANDING;
        fights(ch, whom);
        FighterMove(ch);
        knows_all = true;
        for (int skill : fighter_skills) knows_all &= ch->skills && ch->skills[skill].learned;
    }
    told();
    printf("learned");
    for (int skill : fighter_skills) printf(" %d", ch->skills ? (int)ch->skills[skill].learned : 0);
    putchar('\n');
}

/* How much a blow of somebody does that lands. */
static void saves(void)
{
    struct char_data *ch = person[word()].ch, *whom = person[word()].ch;
    int skill = word(), bonus = word();
    long against = word();
    drawn = 0;
    int is_safe = NewSkillSave(ch, whom, skill, bonus, against);
    printf("%d %ld", is_safe, drawn);
}

static void lands(void)
{
    struct char_data *ch = person[word()].ch;
    struct obj_data *wielded;
    GetWeaponType(ch, &wielded);
    printf("%d", GetWeaponDam(ch, ch, wielded));
}

static void altars(void)
{
    for (int i = 0; res_altar_rooms[i].room; i++)
        printf("%d %d ", res_altar_rooms[i].room, res_altar_rooms[i].maxlvl);
}

int main(int argc, char **file)
{
    if (argc != 4) return 2;
    size_t size = 0;
    char *request = 0;

    list_init(&descriptor_list, 0);
    array_init(&character_list, 64, 64);
    CREATE(zone_table, struct zone_data, 3);
    /* What one new thing in 25 gets on top, a copy of another as well. */
    setup_random_tree();
    boot_objects(file[1]);
    boot_mobiles(file[2]);
    /* Even in a quiet room the receptionist may do a social. */
    int here = open(".", O_RDONLY);
    if (here < 0 || chdir(file[3]) != 0) exit(2);
    boot_social_messages();
    if (fchdir(here) != 0 || close(here) != 0) exit(2);
    kinds = top_of_objt;
    /* As in the list of spec_assign.c. */
    mob_index[real_mobile(VMOB_68)].func = liquid_proc;
    mob_index[real_mobile(VMOB_69)].func = cocoon_proc;
    mob_index[real_mobile(21138)].func = ghostsoldier;
    mob_index[real_mobile(21139)].func = ghostsoldier;
    mob_index[real_mobile(21140)].func = keystone;
    kinds_of_monsters = top_of_mobt;
    top_of_world = LAST;
    assign_spell_pointers();
    assign_command_pointers();
    assign_max_race_attributes();

    while (getline(&request, &size, stdin) > 0) {
        request[strcspn(request, "\n")] = 0;
        rest = request;
        if (is_next("spell")) spell();
        else if (is_next("other_spell")) spell(word());
        else if (is_next("types")) types(0);
        else if (is_next("also_types")) types(word());
        else if (is_next("loses_trail")) {
            ending_trail = person[0].ch->hunt_info;
            if (!ending_trail || number_of(ending_trail->victim) != word()) exit(6);
            types(0);
            if (ending_trail || person[0].ch->hunt_info) {
                fputs("the old trail was left behind\n", stderr);
                exit(23);
            }
        }
        else if (is_next("dies")) {
            struct char_data *ch = person[word()].ch;
            drawn = 0;
            wounds(ch, GET_HIT(ch) + 11);
            state();
        }
        else if (is_next("pulses")) pulses(false);
        else if (is_next("second")) pulses(true);
        else if (is_next("returns")) returns();
        else if (is_next("passes")) passes();
        else if (is_next("suffers")) suffers();
        else if (is_next("learns")) learns();
        else if (is_next("goes")) goes();
        else if (is_next("turns")) turns();
        else if (is_next("marks")) {
            while (has_word()) {
                int i = word();
                if (i < 0 || i >= persons) exit(3);
                putchar(IS_SET(person[i].ch->specials.flags, PLR_PKILLER) ? '1' : '0');
            }
        }
        else if (is_next("gift")) gift();
        else if (is_next("nudging")) {
            if (!persons) exit(3);
            long next = person[0].ch->act_ptr;
            if (next != NN_LOOSE && next != NN_FOLLOW && next != NN_STOP) exit(3);
            printf("%ld", next);
        }
        else if (is_next("loses_leader")) {
            if (!persons) exit(3);
            drawn = 0;
            stop_follower(person[0].ch);
            told();
            state();
            printf("all 1\n");
        }
        else if (is_next("orc")) {
            struct char_data *ch = the_orc();
            if (ch->hunt_info && ch->hunt_info->victim) exit(3);
            printf("%d %d %d /", ch->act_ptr != 0,
                   ch->hunt_info ? (int) ch->hunt_info->dest : -1,
                   ch->hunt_info ? (int) ch->persist : 0);
            if (ch->player.long_descr) put_letters(ss_data(ch->player.long_descr));
        }
        else if (is_next("left_on_trail")) {
            struct char_data *ch = person[word()].ch;
            printf("%d", ch->hunt_info ? (int)ch->persist : -1);
        }
        else if (is_next("lands")) lands();
        else if (is_next("saves")) saves();
        else if (is_next("delivery")) {
            int who = word();
            if (who < 0 || who >= persons) exit(3);
            struct char_data *ch = person[who].ch;
            if (ch->hunt_info && ch->hunt_info->victim) exit(3);
            printf("%ld %d %d %d", ch->act_ptr, (int) ch->in_room,
                   ch->hunt_info ? (int) ch->hunt_info->dest : -1,
                   ch->hunt_info ? (int) ch->persist : 0);
        }
        else if (is_next("blast")) {
            int who = word();
            if (who < 0 || who >= persons) exit(3);
            struct char_data *ch = person[who].ch;
            if (ch->gone) exit(3);
            printf("%d %d %d %d", ch->skills != 0, (int) ch->player.clss,
                   (int) GET_LEVEL(ch, PSI_LEVEL_IND), has_learned(ch, SKILL_PSIONIC_BLAST));
        }
        else if (is_next("sought")) {
            struct char_data *ch = person[word()].ch;
            if (ch->hunt_info && !ch->hunt_info->victim) exit(3);
            printf("%d", ch->hunt_info ? number_of(ch->hunt_info->victim) : -1);
        }
        else if (is_next("altars")) altars();
        else {
            if (is_next("scene")) scene();
            else if (is_next("miss_second_gate")) miss_gate = 2;
            else if (is_next("replaces_target")) replaces_target();
            else if (is_next("hour")) time_info.hours = word();
            else if (is_next("outpost")) {
                top_of_world = Trap;
                for (int room = START_ROOM + 1; room <= Trap; room++)
                    new_room(room, 2, SECT_INSIDE, 0);
            }
            else if (is_next("arrives")) {
                int who = word();
                int to = word();
                if (who < 0 || who >= persons || !real_roomp(to)) exit(3);
                struct char_data *ch = person[who].ch;
                if (ch->hunt_info) path_kill(ch->hunt_info);
                ch->hunt_info = 0;
                ch->persist = 0;
                char_from_room(ch);
                char_to_room(ch, to);
            }
            else if (is_next("marked")) {
                struct char_data *ch = person[word()].ch;
                if (word()) SET_BIT(ch->specials.flags, PLR_PKILLER);
                else REMOVE_BIT(ch->specials.flags, PLR_PKILLER);
            }
            else if (is_next("room")) set_room();
            else if (is_next("gone")) room_db[word()] = 0;
            else if (is_next("goes_to")) goes_to();
            else if (is_next("rebuild")) rebuild_field();
            else if (is_next("rezone")) room_db[HERE]->zone = room_db[FAR]->zone;
            else if (is_next("door")) new_door();
            else if (is_next("person")) new_person();
            else if (is_next("under")) under();
            else if (is_next("grown")) grown();
            else if (is_next("thing")) new_thing();
            else if (is_next("rots")) rots();
            else if (is_next("dead")) dead();
            else if (is_next("died")) died();
            else if (is_next("owner")) owner();
            else if (is_next("away")) is_away();
            else if (is_next("left")) left();
            else if (is_next("limit")) limit();
            else if (is_next("arms")) arms();
            else if (is_next("program")) {
                int which = word();
                program[which] = word();
            }
            else if (is_next("follows")) {
                /* As add_follower does, and nobody reads it. */
                struct follow_type *one;
                CREATE(one, struct follow_type, 1);
                struct char_data *ch = one->follower = person[word()].ch;
                ch->master = person[word()].ch;
                one->next = ch->master->followers;
                ch->master->followers = one;
            } else if (is_next("fights")) {
                struct char_data *ch = person[word()].ch;
                fights(ch, person[word()].ch);
            } else if (is_next("blows")) {
                struct char_data *ch = person[word()].ch;
                ch->specials.bonus_attks = word();
            } else if (is_next("holds")) {
                struct char_data *ch = person[word()].ch, *whom = ch->specials.fighting;
                ch->specials.binding = whom;
                whom->specials.binded_by = ch;
            } else if (is_next("rides")) {
                struct char_data *ch = person[word()].ch;
                ch->specials.mounted_on = person[word()].ch;
                ch->specials.mounted_on->specials.ridden_by = ch;
            }
            else if (is_next("hates")) {
                struct char_data *ch = person[word()].ch;
                if (!AddHated(ch, person[word()].ch)) exit(2);
            }
            else if (is_next("start_hunt")) {
                struct char_data *ch = person[word()].ch;
                SetHunting(ch, person[word()].ch);
            }
            else if (is_next("hunts")) {
                struct char_data *ch = person[word()].ch;
                ch->hunt_info = path_to_char(ch->in_room, person[word()].ch, 1000, HUNT_THRU_DOORS);
            }
            else if (is_next("ready")) ready(person[word()].ch);
            else if (is_next("falls")) {
                struct char_data *ch = person[word()].ch;
                GET_POS(ch) = word();
            }
            else if (is_next("unknown")) {
                int omit = word();
                if (omit == 1) top_of_objt = top_of_mobt = -1;
                if (omit == 2) {
                    hidden_bottle = real_object(BREW_INDEX);
                    if (hidden_bottle <= 0) exit(6);
                    /* Keep the table in order for real_object and restore the number next scene. */
                    obj_index[hidden_bottle].virt = obj_index[hidden_bottle - 1].virt;
                }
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
