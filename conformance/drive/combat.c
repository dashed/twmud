/* A fight in the C++ server, without the rest of the game: this program has the server's own
 * fight.c, and is linked with its other objects (compile::driver). All random numbers and all that
 * is told to somebody, whoever in the server asks for it, come through here, in the order in which
 * they come. What fight.c calls in parts of the server that are not about fighting is replaced by
 * functions that say so and answer what they were told to: fleeing, programs, special procedures,
 * spells, hatred, wear of items, saving.
 *
 * ---- What one round draws ----
 *
 * perform_violence goes through combat_list, the one who began last first. Whoever begins to fight
 * in a round is put before all, and strikes in the next one. For each:
 *
 *   in a peaceful room, or against themselves: they stop, without a draw
 *   who holds somebody (`binding`) does not strike, and draws nothing
 *   who is held: NewSkillSave, and if it fails dice(3, level) of damage, as below from (D)
 *   everybody else:
 *     a monster hates whom it fights: number(1,40), unless it does already. What comes of the draw
 *       changes nothing
 *     attacks (get_attack_count), for players only: with SKILL_LIMB number(1,101), at level 50 and
 *       100 of a shifter once more each; then eleven number(1,101), one for each SKILL_MELEE,
 *       whether they know it or not, unless they have another shape
 *     each attack is a blow (B). After it, for who fights with two weapons and still has an
 *       opponent, number(1,100), and maybe another blow
 *     then a special procedure, programs of the monster, and those of items
 *
 * (B) A blow, root_hit:
 *     RideCheck of who strikes from a mount, or of who sits on who strikes
 *     HitOrMiss, each only if it applies, and the first that says so ends it:
 *       paralysed, webbed, or not on their feet: it hits, without a draw
 *       AFF_ILLUSION: number(1, level/10), number(1,5): equal is a miss
 *       a shield and the skill: number(1, level/20), number(1,5): equal is a miss
 *       who has skills or AFF_DODGE: percent(), of the other generator
 *       who strikes is blind and has learned to fight so: number(1,101)
 *       number(1,100) below the chance is a hit
 *     a hit: the dice of the weapon, or of the bare hands. number(1, n) with n below 1 is no draw if
 *       n is 0
 * (D) damage:
 *     tired: number(1,2) for the text; nearly dead: number(1,2) for the text
 *     DamageStuff, which draws for the items; the life saver; RideCheck of who is struck
 *     number(1,60): 55 is double, 50 half as much again
 *     in the same room nine times number(1,5), for the shields of fire, electricity, cold, poison,
 *       energy, acid, vampires, mana and movement, whether there is one or not. One that acts draws
 *       dice(level, 3), for movement dice(level, 1); and poison number(1,10) after it
 *     the text: number(0,3) for a miss with a weapon, dice(1, texts) for a spell
 *     badly hurt: number(1,2) for a text, and then they may flee
 *     RideCheck of who is struck
 *     who dies: see below
 *     if the blow was positive and they lived, number(1,10), and below 3 the weapon spells
 *
 * A death, in DamageEpilog and die:
 *     a player: number(0,13) for what a monster brags, then the announcement: number(0,11), or
 *       number(0,2) in the arena
 *     programs. A monster cries as mprog_death_trigger ends, and again below
 *     number(0,18) for the slot of each of at most two items that a player takes from a player
 *     number(1,20): 19 and 20 are for a piece of the body, number(0,20)
 *     the cry: number(0,13), 5 leaves a head; then number(0,13) for each open exit, north first
 *     the corpse
 *
 * ---- Requests ----
 *
 * A request on each line, with numbers. Rooms, characters and items count from 0.
 *
 *   new                     start again, with nothing there
 *   room FLAGS SECTOR       exits: exit ROOM DIRECTION TO INFO
 *   character ROOM          a player, standing, a warrior of level 1. They come before those who are there
 *   be C WHAT VALUE         as be() has it
 *   be C team N             the value of the variable "ctf_team"
 *   record C AFFECTED RESISTS IMMUNE SUFFERS       a monster of a kind of its own, which has these
 *                           flags in the file. They stay when an effect ends that gives them too
 *   shape C OTHER           C is the shape of the other one from now on, who is a player in no company, as
 *                           skills and spells do it that change somebody. The other body waits
 *   field                   the room that came last has the number 33300
 *   effect C SPELL          affected by it
 *   go C ROOM               they are somewhere else
 *   item TYPE V0 V1 V2 V3 EXTRA RENT WEIGHT        then carry I C, wear I C SLOT, fall I ROOM
 *   arm I SLOT              whoever carries it puts it on, with all that it does (raw_equip)
 *   apply I LOCATION MODIFIER
 *   put I J                 into another item
 *   called C TITLE, known C NAME     the name with which they log in, or the words that mean a monster
 *   kept I                  no killer takes it
 *   falls I                 its program lays it on the floor when somebody takes it off
 *   loose I                 anybody can pick it up
 *   folder PATH             from now on the copy of a player's corpse is written, in this folder
 *   deaths PATH             from now on a death is the server's own to its end: corpses and heads are of
 *                           the kinds in this file, and whoever died leaves by extract_dead_char.
 *                           Without it an item of no kind stands for both, and they are just gone
 *   chaos N, killable N     CHAOS and PKILLABLE, until `new`
 *   follow C LEADER, mount C MOUNT, hold C OTHER
 *   aims C OTHER            set_fighting for an ordinary monster, before any messages or draws
 *   mprog                   the distant Listener reads only LOG_MPROG until `new`
 *   choices N...            what the next draws choose: the number N % size of those from the
 *                           lowest on. When there are none left, a generator of its own goes on
 *   then N gone C           what comes of the event number N, from 0: a program may end somebody,
 *   then N go C ROOM        or move them
 *   be C listens 1          from now on, everybody reads through the server's own act: `read C TEXT`
 *                           stands behind what is told
 *   be C flees HOW          whoever flees, or gets the spell of a weapon, leaves the game (1), has whom
 *                           they fight leave it (2), or
 *                           goes to the room HOW - 3. The same comes of `does_0` to `does_4`: a
 *                           special procedure, a program of a monster for its health, one of the older
 *                           and one of the newer kind for a fight, and the programs of items. `does_5` is
 *                           a program for whom they kill, `does_6` and `does_7` are the two kinds for their
 *                           own death. With 2, the other one of the two leaves, but nobody takes the
 *                           dying out of the game but themselves, as with mppurge
 *   be C loots 1            they take what they can from whom they have killed, with the server's own
 *                           get_out_of. Without it only `get C TEXT` says what they would take
 *   be C clear HOW          0 if the way is not clear to whom they charge, or 1, or 2 and the room to
 *                           which it leads
 *   be C dozes 1            they fall asleep on that way
 *   hate C OTHER            C hates the other one
 *   under C SPELL ON BY FLAGS         an effect that changes something: affected_type
 *   blow C OTHER TYPE       hit
 *   missile C OTHER N TYPE  MissileDamage; throw C OTHER TYPE is MissileHit
 *   damage C OTHER N TYPE   damage
 *   shot C OTHER I DIRECTION RANGE   range_hit, with an item that nobody has, or C
 *   shoot C OTHER           shoot, with the bow that they hold and the arrow that they wield
 *   round                   perform_violence
 *   steps                   from now on, a round answers after each turn too, and does what it is asked
 *                           then: anything but another round. `on` lets it go on
 *   stop C                  stop_fighting
 *   start C OTHER           set_fighting
 *   run C                   do_flee, out of fear and by no command
 *   charge C OTHER, halt C  start_charging to the north, and stop_charging
 *   die C                   die
 *   cure C                  spell_cure_light, which they cast on themselves
 *   gain C N, heals C N     gain_exp, and gain_exp_heal
 *   regenerate C            what the slatherer does when it has nothing else to do: regenerator
 *   paralyze C D            spell_paralyze, which C casts on D
 *   stun C                  stun, by nobody
 *   bash C D                do_bash: C at D, whom they fight
 *   unseat C                Dismount, so that they sit where they had a mount
 *   consider C OTHER        do_consider
 *   skill C OTHER N         do_thrust, do_pinch, do_stun or do_heroic_rescue (which ignores OTHER)
 *   eye C D                 StatTeller: what the palmreader C does in a round to D, whom they fight
 *   burst C                 do_doorbash: C breaks open the door to the north
 *   last C OTHER            all but OTHER stop fighting C
 *   pass C OTHER            trans_fights from C to OTHER, then extract_char on C
 *   leave C                 extract_char
 *   take I C                out of the item in which it is, as with get
 *   dissolve I              the time of a player's corpse is over: pc_corpse_timer
 *   end I                   extract_obj
 *   restart                 loadcorpse: what comes of the copy lies in a room
 *   hour                    give_regens. `limit C N MOST` says with how many hit points somebody
 *                           would come out of it, and how many they can have
 *   pick C HOW              FindVictim, FindMetaVictim, FindAnAttacker
 *   see                     nothing
 *
 * From `blow` on they answer with a line of JSON: everything that happened, and all that is so. */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "constants.h"
#include "find.h"
#include "handler.h"
#include "interpreter.h"
#include "mobprog2.h"
#include "multiclass.h"
#include "opinion.h"
#include "spec.h"
#include "proto.h"
#include "race.h"
#include "scrap.h"
#include "spec.h"
#include "spell_util.h"
#include "spells.h"
#include "spelltab.h"
#include "statistic.h"
#include "texts.h"
#include "track.h"
#include "util_str.h"
#include "utility.h"

/* ---- Files of the server of which some functions are replaced for all of it ---- */

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_telling
#define special_affect_type special_affect_type_for_telling
#define specialaffects specialaffects_for_telling
/* Of the types that the server's headers give them. */
typedef __typeof__(act) act_type;
typedef __typeof__(send_to_char) tells_somebody;
typedef __typeof__(send_to_room) tells_room;
#define act comm_act
#define send_to_char comm_send_to_char
#define send_to_char_formatted comm_send_to_char_formatted
#define send_to_room comm_send_to_room
#define send_to_room_formatted comm_send_to_room_formatted
act_type act;
tells_somebody send_to_char, send_to_char_formatted;
tells_room send_to_room, send_to_room_formatted;
/* inet.h declares these otherwise than the C library, whose header main.c has. */
#define inet_addr comm_inet_addr
#define inet_network comm_inet_network
#define inet_makeaddr comm_inet_makeaddr
#define inet_lnaof comm_inet_lnaof
#define inet_netof comm_inet_netof
/* Without a guard: what is imported comes once, also for comm.c and recept.c. */
#import "trackchar.h"
#include "comm.c"
#undef inet_addr
#undef inet_network
#undef inet_makeaddr
#undef inet_lnaof
#undef inet_netof
#undef act
#undef send_to_char
#undef send_to_char_formatted
#undef send_to_room
#undef send_to_room_formatted
#undef ban_list_element
#undef special_affect_type
#undef specialaffects

#define number library_number
#define dice library_dice
#include "util_num.c"
#undef number
#undef dice

#define number_range second_number_range
#define number_percent second_number_percent
#include "xrand.c"
#undef number_range
#undef number_percent

extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern struct zone_data *zone_table;
extern array_t character_list, object_list;
extern struct char_data *combat_list, *charging_list, *combat_next_dude, *charging_next_dude;

enum { MOST = 4096, FIRST_ROOM = 3001, KINDS = 100 };

/* The numbers of the two rooms that the server itself knows: where a body waits while its player is in
 * another one, and an arena in which nobody goes back to theirs to die. */
enum { STORE = 3, FIELD = 33300 };
static struct room_data store;
static int field = -1;

static int rooms, characters, items, events, effects;
static struct char_data *who[MOST];
static struct obj_data *what[MOST];
static bool falls[MOST];
static struct { int after; bool gone; int who; long room; } effect[MOST];
/* What somebody is told to do, or has done to them. */
static struct {
    long flees, clear, dozes, sees, dies, survives, wears, unsaved, loots;
    /* In a turn: with a special procedure, with one of three programs of a monster, and with the
     * programs of items. Then as they kill, and with two programs as they die. */
    long does[8];
} fate[MOST];

/* The connections of those who read. */
static struct descriptor_data line[MOST];
static bool listening;

/* The rest of the server says things too, such as that somebody stops following. Their words are
 * for the part that they belong to. */
static bool silent;

/* -1 is none. */
static int character(const struct char_data *ch)
{
    for (int i = 0; i < characters; i++)
        if (ch && who[i] == ch) return i;
    return -1;
}

/* An item that the server made itself gets the next number when it is first seen. */
static int item(struct obj_data *obj)
{
    if (!obj) return -1;
    for (int i = 0; i < items; i++)
        if (what[i] == obj) return i;
    if (items == MOST) exit(3);
    what[items] = obj;
    return items++;
}

static int room(long number)
{
    if (number == FIELD) return field;
    return number < FIRST_ROOM ? -1 : number - FIRST_ROOM;
}

static long numbered(long room) { return room == field ? FIELD : FIRST_ROOM + room; }

static void put_text(const char *text)
{
    putchar('"');
    for (; text && *text; text++) printf("%02x", (unsigned char)*text);
    putchar('"');
}

/* ---- What happens ---- */

/* Whoever is out of the game hears nothing more of it. */
static void hangs_up(int n) { list_delete(&descriptor_list, &line[n].link); }

static void leave_the_world(struct char_data *ch)
{
    int n = character(ch);
    if (n < 0) return;
    /* What becomes of a connection is not asked here, nor what others read of it, but for those who
     * fought them. */
    int own = character(real_character(ch));
    hangs_up(own);
    ch->desc = 0;
    bool before = silent;
    silent = before || listening;
    extract_char(ch);
    silent = before;
    who[n] = who[own] = 0;
}

/* An event is a list: its name, and what it is about. What comes of it is done when it is told. */
static void event(const char *name) { printf(events ? ",[\"%s\"" : "[\"%s\"", name); }

static void done(void)
{
    putchar(']');
    int now = events++;
    for (int i = 0; i < effects; i++) {
        struct char_data *ch = who[effect[i].who];
        if (effect[i].after != now || !ch) continue;
        if (effect[i].gone) leave_the_world(ch);
        else {
            if (ch->in_room != NOWHERE) char_from_room(ch);
            char_to_room(ch, numbered(effect[i].room));
        }
    }
}

static void about(const char *name, struct char_data *ch)
{
    event(name);
    printf(",%d", character(ch));
    done();
}

static void about_two(const char *name, struct char_data *ch, struct char_data *other)
{
    event(name);
    printf(",%d,%d", character(ch), character(other));
    done();
}

static void about_number(const char *name, struct char_data *ch, long number)
{
    event(name);
    printf(",%d,%ld", character(ch), number);
    done();
}

/* ---- Random numbers ---- */

static unsigned choice[MOST];
static int choices, chosen;
static unsigned more;

/* One of `size` numbers from 0 on. */
static unsigned choose(unsigned size)
{
    if (chosen < choices) return choice[chosen++] % size;
    more = more * 1103515245u + 12345u;
    return (more >> 8) % size;
}

static int drew(const char *how, int a, int b, int result)
{
    event(how);
    printf(",%d,%d,%d", a, b, result);
    done();
    return result;
}

/* As the server's own: with `to` below `from` it counts up from `from`, and with `to` one below
 * there is no draw. */
int number(int from, int to)
{
    int span = to - from + 1;
    if (!span) return from;
    return drew("number", from, to, from + (int)choose(span < 0 ? -span : span));
}

int dice(int count, int sides)
{
    if (sides <= 0 || count <= 0) return library_dice(count, sides);
    return drew("dice", count, sides, count + (int)choose(count * (sides - 1) + 1));
}

int number_range(int from, int to)
{
    if (to <= from) return from;
    return drew("range", from, to, from + (int)choose(to - from + 1));
}

int number_percent(void) { return drew("percent", 1, 100, 1 + (int)choose(100)); }

/* ---- What somebody reads ---- */

/* What has come to everybody since the last time. */
static void heard(void)
{
    char text[MAX_STRING_LENGTH];
    for (int i = 0; i < characters; i++)
        while (get_from_q(&line[i].output, text, sizeof text)) {
            event("read");
            printf(",%d,", i);
            put_text(text);
            done();
        }
}

void act(const char *text, int hide, struct char_data *ch, struct obj_data *obj,
         const act_other &other, int to)
{
    if (silent || !text || !*text) return;
    event("act");
    printf(",");
    put_text(text);
    printf(",%s,%d,%d,%d,%d", hide ? "true" : "false", character(ch), item(obj),
           character(other.who), to);
    done();
    if (!listening) return;
    comm_act(text, hide, ch, obj, other, to);
    heard();
}

static void told(const char *how, int n, const char *text)
{
    if (silent || !text) return;
    event(how);
    printf(",%d,", n);
    put_text(text);
    done();
}

/* The same through the server's own. */
#define TOLD(how, n, really)             \
    do {                                 \
        told(how, n, text);              \
        if (listening && !silent) {      \
            really;                      \
            heard();                     \
        }                                \
    } while (0)

void send_to_char(const char *text, struct char_data *ch)
{
    TOLD("tell", character(ch), comm_send_to_char(text, ch));
}
void send_to_char_formatted(const char *text, struct char_data *ch)
{
    TOLD("tell_colored", character(ch), comm_send_to_char_formatted(text, ch));
}
void send_to_room(const char *text, int number)
{
    TOLD("tell_room", room(number), comm_send_to_room(text, number));
}
void send_to_room_formatted(const char *text, int number)
{
    TOLD("tell_room_colored", room(number), comm_send_to_room_formatted(text, number));
}

/* With another type than the server's these would be functions beside its own, which nobody calls:
 * then a name means two things, and this does not compile. */
typedef __typeof__(act) one_act;
typedef __typeof__(send_to_char) one_send_to_char;
typedef __typeof__(send_to_char_formatted) one_send_to_char_formatted;
typedef __typeof__(send_to_room) one_send_to_room;
typedef __typeof__(send_to_room_formatted) one_send_to_room_formatted;

/* ---- What other parts of the server would do ---- */

static struct descriptor_data ear;     /* somebody far away, who reads what everybody does */
static struct char_data listener;

static void told_brag(struct char_data *ch, struct char_data *vict)
{
    char text[MAX_STRING_LENGTH];
    brag(ch, vict);
    if (listening) heard();
    if (get_from_q(&ear.output, text, sizeof text)) told("tell_all", -1, text);
}

static void told_fall(struct char_data *ch, struct char_data *mount)
{
    about_two("fall", ch, mount);
    if (listening) FallOffMount(ch, mount);
}

static void told_wear(struct char_data *ch, int type, int dam)
{
    event("wear");
    printf(",%d,%d,%d", character(ch), type, dam);
    done();
}

static void told_scrap(struct char_data *ch, struct obj_data *obj, int)
{
    int n = item(obj);
    event("scrap");
    printf(",%d,%d", character(ch), n);
    done();
    what[n] = 0;
    extract_obj(obj);
}

static void told_poison(ubyte level, struct char_data *ch, struct char_data *victim)
{
    event("poison");
    printf(",%d,%d,%d", level, character(ch), character(victim));
    done();
}

static void go_to(struct char_data *ch, long to)
{
    char_from_room(ch);
    char_to_room(ch, numbered(to));
}

/* What comes of something that somebody does: `be C flees`. */
static void comes(struct char_data *ch, long how)
{
    if (how == 1) leave_the_world(ch);
    else if (how == 2 && ch->specials.fighting) leave_the_world(ch->specials.fighting);
    else if (how > 2) go_to(ch, how - 3);
}

static void told_flee(struct char_data *ch, char *, int)
{
    int n = character(ch);
    about("flee", ch);
    if (n >= 0) comes(ch, fate[n].flees);
}
static void told_look(struct char_data *ch, char *, int) { about("look", ch); }
static void told_move(struct char_data *ch, char *, int cmd)
{
    int n = character(ch);
    about_number("move", ch, cmd);
    if (n >= 0 && fate[n].clear > 1) go_to(ch, fate[n].clear - 2);
    if (n >= 0 && fate[n].dozes) GET_POS(ch) = POSITION_SLEEPING;
}
/* They take something out of what is left of somebody. With `loots` the server's own does it too. */
static void told_loot(struct char_data *ch, const char *some, struct obj_data *from)
{
    int n = character(ch);
    char text[MAX_STRING_LENGTH];
    sprintf(text, "%s %s", some, OBJ_NAME(from));
    told("get", n, text);
    if (n >= 0 && fate[n].loots) get_out_of(ch, some, from);
}
static int told_off(struct char_data *ch, int slot, int verbose)
{
    struct obj_data *obj = ch->equipment[slot];
    int is_off = remove_equip(ch, slot, verbose);
    if (is_off && falls[item(obj)]) {
        about_number("falls", ch, item(obj));
        obj_from_char(obj);
        obj_to_room(obj, ch->in_room);
    }
    return is_off;
}
static void told_hunt(struct char_data *ch, struct char_data *v)
{
    about_two("hunt", ch, v);
    SET_BIT(ch->specials.mob_act, ACT_ROAM);
}
static void told_stand(struct char_data *ch)
{
    about("stand", ch);
    StandUp(ch);
}
#include "saves.h"
/* With what the file has then, as far as something here changes it. A monster has none, unless a god is
 * in it. Below 0 if it cannot be written. */
static int told_save(struct char_data *ch, ...)
{
    int n = character(ch);
    if (!IS_PC(ch) && !ch->orig) return 1;
    are_written(ch);
    event("saved");
    printf(",%d,%d,%d,%d,%d,%d,%lld,%d,%d,%d,%d,%d", n, GET_HIT(ch), GET_MANA(ch), GET_MOVE(ch), GET_GOLD(ch),
           GET_BANK(ch), (long long)GET_EXP(ch), GET_COND(ch, 0), GET_COND(ch, 1), GET_COND(ch, 2),
           GET_ALIGNMENT(ch), ch->affected != 0);
    done();
    return n >= 0 && fate[n].unsaved ? -1 : 1;
}

static int asked_clear(struct char_data *ch, long, int dir)
{
    int n = character(ch);
    about_number("clear", ch, dir);
    return n < 0 ? 0 : fate[n].clear;
}

static int asked_sight(struct char_data *ch, struct char_data *other, int *range, int *dir)
{
    int n = character(ch);
    if (n >= 0 && fate[n].sees < 0) return can_see_linear(ch, other, range, dir);
    about_two("sight", ch, other);
    *range = *dir = 0;
    return n < 0 ? -1 : fate[n].sees - 1;
}

/* `deaths` */
static bool is_whole_death;

static void told_forgets(struct char_data *ch)
{
    about("forgets", ch);
    if (is_whole_death) DeleteHatreds(ch);
}
static void told_calm(struct char_data *ch)
{
    if (is_whole_death) DeleteFears(ch);
}

static void told_follow(struct char_data *ch)
{
    int leader = character(ch->master);
    silent = true;
    stop_follower(ch);
    silent = false;
    event("unfollow");
    printf(",%d,%d", character(ch), leader);
    done();
}

static void does(const char *name, int which, struct char_data *ch, struct char_data *v)
{
    int n = character(ch);
    about_two(name, ch, v);
    if (n >= 0) comes(ch, fate[n].does[which]);
}
/* A program about a death, which may be the end of either. A monster can take itself out of the game
 * while it dies, or be taken, and `mppurge` leaves players alone. */
static void ends(const char *name, int which, struct char_data *ch, struct char_data *other,
                 struct char_data *dead)
{
    int n = character(ch);
    about_two(name, ch, other);
    if (n < 0) return;
    long how = fate[n].does[which];
    struct char_data *goes = how == 1 ? ch : other;
    if (how != 1 && how != 2) comes(ch, how);
    else if (goes != dead || (!IS_PC(goes) && (goes == ch || !goes->dies))) leave_the_world(goes);
}
static void told_kill2(struct char_data *ch, struct char_data *v) { ends("kill2", 5, ch, v, v); }
/* It cries too, as the server's own does. */
static void told_death1(struct char_data *ch, struct char_data *k)
{
    ends("death1", 6, ch, k, ch);
    if (!ch->gone) death_cry(ch);
}
static void told_death2(struct char_data *ch, struct char_data *k) { ends("death2", 7, ch, k, ch); }
static void told_health(struct char_data *ch, struct char_data *v) { does("health", 1, ch, v); }
static void told_fight1(struct char_data *ch, struct char_data *v) { does("fight1", 2, ch, v); }
static void told_fight2(struct char_data *ch, struct char_data *v) { does("fight2", 3, ch, v); }
static void told_items(struct char_data *ch, struct char_data *v) { does("items", 4, ch, v); }

/* Only players have such programs asked for them. */
static int asked_zone_death(struct char_data *ch)
{
    int n = character(ch);
    if (!IS_PC(ch)) return 0;
    about("zone_death", ch);
    return n >= 0 && fate[n].dies;
}

static int asked_arena(struct char_data *ch)
{
    int n = character(ch);
    if (!IS_PC(ch)) return 0;
    about("arena", ch);
    if (n >= 0 && fate[n].survives == 2) leave_the_world(ch);
    return n >= 0 && fate[n].survives == 1;
}

static int told_special(void *monster, struct char_data *, int, char *, int)
{
    struct char_data *ch = (struct char_data *)monster;
    does("special", 0, ch, ch->specials.fighting);
    return 0;
}

/* The one that was asked for last. */
static int spell_number;

static void told_spell(ubyte level, struct char_data *ch, char *, int type, struct char_data *v,
                       struct obj_data *)
{
    event("spell");
    printf(",%d,%d,%d,%d,%d,%d", level, character(ch), character(v), spell_number, type,
           v ? room(v->in_room) : -1);
    done();
    if (character(v) >= 0) comes(v, fate[character(v)].flees);
}

static struct spell_info *asked_spell(int number)
{
    static struct spell_info spell;
    if (number <= 0) return 0;
    spell.spell_pointer = told_spell;
    spell_number = number;
    return &spell;
}


static struct obj_data *told_make(int number, int type, int = 0)
{
    struct obj_data *obj = is_whole_death ? make_object(number, type) : create_object();
    if (!is_whole_death) obj->item_number = obj->saved_number = NOTHING;
    obj->in_room = NOWHERE;
    event("make");
    printf(",%d,%d", number, item(obj));
    done();
    return obj;
}

/* fight.c */
int pc_corpse_timer(object_event *, long);

/* Behind the item: whether it is the timer of a player's corpse, and in how many hours. */
static event_t *told_timer(event_t *event_, long, event_func how, char *)
{
    struct obj_data *obj = ((object_event *)event_)->object;
    event("timer");
    printf(",%d,%d,%d", item(obj), how == (event_func)pc_corpse_timer, obj->obj_flags.timer);
    done();
    return event_;
}

/* There is a folder for the copy of a corpse. */
static bool has_folder;

static int told_corpse(struct obj_data *obj, long at)
{
    event("corpse_saved");
    printf(",%d,%d,%d", item(obj), room(at), obj->obj_flags.timer);
    done();
    return has_folder ? savecorpse(obj, at) : 1;
}

/* ---- Whoever died leaves in the server's own way: extract_dead_char ---- */

/* Only those who play have somebody who hears of it. */
static void told_died(struct char_data *ch) { if (IS_PC(ch)) about("died", ch); }

/* Nothing but a death saves somebody for a rent of this kind. That one is told. All others are the
 * server's own SaveChar. */
static struct AfterADeath { operator int() const { return AUTO_RENT; } } after_a_death;
static int SaveChar(struct char_data *ch, AfterADeath, int) { return told_save(ch); }
#undef AUTO_RENT
#define AUTO_RENT after_a_death
#define gmcp_died told_died
#define do_look told_look
#define ban_list_element ban_list_element_for_renting
#define special_affect_type special_affect_type_for_renting
#define specialaffects specialaffects_for_renting
#define attack_hit_type attack_hit_type_for_renting
#include "recept.c"
#undef gmcp_died
#undef do_look
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

static void told_dead(struct char_data *ch)
{
    int n = character(ch);
    about_number("dead", ch, GET_EXP(ch));
    event("raised_with"); /* what a resurrection gives back */
    printf(",%d,%d,%d,%d,%ld", character(ch), ch->res_info.valid, ch->res_info.clss,
           ch->res_info.level, ch->res_info.exp);
    done();
    told("called", character(ch), ss_data(ch->player.title));
    if (!is_whole_death) {
        leave_the_world(ch);
        return;
    }
    extract_dead_char(ch);
    if (!ch->gone) return;
    /* The menu is not for the game to say. */
    char text[MAX_STRING_LENGTH];
    while (get_from_q(&line[n].output, text, sizeof text)) {}
    about("left", ch);
    hangs_up(n);
    who[n] = 0;
}

static void told_file(const char *text, const char *) { told("log_kill", -1, text); }
/* This is the first thing about a death. */
static void told_ring(const char *, ...)
{
    event("killed");
    done();
}

/* ---- What somebody learns is the server's own: gain_exp ---- */

#define SaveChar told_save
#define ban_list_element ban_list_element_for_learning
#define special_affect_type special_affect_type_for_learning
#define specialaffects specialaffects_for_learning
#define attack_hit_type attack_hit_type_for_learning
/* The server has a limits.h of its own, which hides that of the C library here. */
#ifndef ULONG_MAX
#define ULONG_MAX (~0ul)
#endif
#include "utility.c"
#undef SaveChar
#undef attack_hit_type
#undef ban_list_element
#undef special_affect_type
#undef specialaffects

static void told_experience(struct char_data *ch, int gain)
{
    about_number("experience", ch, gain);
    gain_exp(ch, gain);
}

/* magic.c */
void spell_cure_light(ubyte, struct char_data *, int, struct char_data *, struct obj_data *);
void spell_paralyze(ubyte, struct char_data *, int, struct char_data *, struct obj_data *);

/* skills.c and act.other.c */
void do_bash(struct char_data *, char *, int);
void do_thrust(struct char_data *, char *, int);
void do_pinch(struct char_data *, char *, int);
void do_stun(struct char_data *, char *, int);
void Dismount(struct char_data *, struct char_data *, int);

/* act.wizard.c */
void trans_fights(struct char_data *, struct char_data *);

/* ---- An hour is the server's own: give_regens ---- */

/* Whose hit points come back: only for them is the most asked with hit_limit. */
static struct char_data *recovers;
static int told_limit(struct char_data *ch)
{
    recovers = ch;
    return hit_limit(ch);
}
static int told_come_back(int has, int gain, int hours, int most)
{
    if (recovers) {
        event("limit");
        printf(",%d,%d,%d", character(recovers), has + gain * hours, most);
        done();
        recovers = 0;
    }
    return come_back(has, gain, hours, most);
}

/* The server's own writes past send_to_char_formatted as it is here. */
static void told_in_color(struct char_data *ch, const char *format, ...)
{
    char text[MAX_STRING_LENGTH];
    va_list args;
    va_start(args, format);
    vsnprintf(text, sizeof text, format, args);
    va_end(args);
    send_to_char_formatted(text, ch);
}

#define hit_limit told_limit
#define come_back told_come_back
#define cprintf told_in_color
#define ban_list_element ban_list_element_for_resting
#define special_affect_type special_affect_type_for_resting
#define specialaffects specialaffects_for_resting
#define attack_hit_type attack_hit_type_for_resting
#include "periodic.c"
#undef hit_limit
#undef come_back
#undef cprintf
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

static void pass_hour(void)
{
    /* Nobody is idle for so long that they are sent to another room. */
    for (int i = 0; i < characters; i++)
        if (who[i]) who[i]->specials.timer = 0;
    give_regens(0);
}

/* ---- The file itself ---- */

#define brag told_brag
#define FallOffMount told_fall
#define DamageStuff told_wear
#define MakeScrap told_scrap
#define poison_effect told_poison
#define do_flee told_flee
#define do_look told_look
#define do_move told_move
#define get_out_of told_loot
#define remove_equip told_off
#define SetHunting told_hunt
#define StandUp told_stand
#define SaveChar told_save
#define clearpath asked_clear
#define can_see_linear asked_sight
#define DeleteHatreds told_forgets
#define DeleteFears told_calm
#define stop_follower told_follow
#define gain_exp told_experience
#define mprog_kill_trigger2 told_kill2
#define mprog_death_trigger told_death1
#define mprog_death_trigger2 told_death2
#define mprog_health_trigger told_health
#define mprog_fight_trigger told_fight1
#define mprog_fight_trigger2 told_fight2
#define oprog_fight_trigger told_items
#define zprog_death_trigger asked_zone_death
#define zprog_arena_trigger asked_arena
#define spell_by_number asked_spell
#define make_object told_make
#define event_queue_pulse told_timer
#define savecorpse told_corpse
#define extract_dead_char told_dead
#define file_log told_file
#define ring_log told_ring
#define ban_list_element ban_list_element_for_fighting
#define special_affect_type special_affect_type_for_fighting
#define specialaffects specialaffects_for_fighting
#define attack_hit_type attack_hit_type_for_fighting
/* The server notes what it is doing, for the log of a crash. In a round that tells here whose turn it
 * is, and when it is over: nothing in perform_violence looks at whoever had it after that.
 * Once it is imported, fight.c cannot include it again and put its own in the place of these. */
#import "state.h"
#undef STATE0
#undef STATE1
static void noted(const char *what);
static void noted_of(const char *what, const char *name);
#define STATE0(what) noted(what)
#define STATE1(what, name) noted_of(what, name)
void stops_fighting(struct char_data *ch);
#define stop_fighting stops_fighting
#include "fight.c"
#include "team.h"
#undef ban_list_element
#define ban_list_element ban_list_element_for_traps
#undef special_affect_type
#define special_affect_type special_affect_type_for_traps
#undef specialaffects
#define specialaffects specialaffects_for_traps
#undef attack_hit_type
#define attack_hit_type attack_hit_type_for_traps
#include "Trap.c"
#undef stop_fighting
#undef do_flee
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#undef stop_follower
#undef make_object
#undef brag

/* Whoever fought somebody who leaves reads what stop_fighting tells: this belongs to the fight. */
void stop_fighting(struct char_data *ch)
{
    bool before = silent;
    silent = false;
    stops_fighting(ch);
    silent = before;
}

/* ---- What there is ---- */

static int put_people(const char *name, struct char_data *first, struct char_data *char_data::*next)
{
    /* A list that leads back into itself is a fault, and must not go on for ever. */
    int length = 0;
    printf("\"%s\":[", name);
    for (struct char_data *ch = first; ch && length < MOST; ch = ch->*next)
        printf(length++ ? ",%d" : "%d", character(ch));
    printf("]");
    return length;
}

static void put_items(const char *name, struct obj_data *first)
{
    int length = 0;
    printf("\"%s\":[", name);
    for (struct obj_data *obj = first; obj; obj = obj->next_content)
        printf(length++ ? ",%d" : "%d", item(obj));
    printf("]");
}

/* A round answers after each turn. */
static bool in_steps;

/* Whose turn has just ended, if a round waits for what it is asked. */
static int turn = -1;

static void everything(void)
{
    if (put_people("combat", combat_list, &char_data::next_fighting) != combatants) {
        fprintf(stderr, "stats disagrees with the list of combatants\n");
        exit(2);
    }
    putchar(',');
    put_people("charging", charging_list, &char_data::next_charging);
    putchar(',');
    put_people("waiting", combat_next_dude, &char_data::next_fighting);
    printf(",\"turn\":%d", turn);
    printf(",\"rooms\":[");
    for (int r = 0; r < rooms; r++) {
        struct room_data *rp = room_db[numbered(r)];
        printf(r ? ",{" : "{");
        put_people("people", rp->people, &char_data::next_in_room);
        putchar(',');
        put_items("items", rp->contents);
        putchar('}');
    }
    printf("],\"characters\":[");
    for (int c = 0; c < characters; c++) {
        struct char_data *ch = who[c];
        if (c) putchar(',');
        /* A shape goes without a word when somebody is back in their own body. */
        if (!ch || ch->gone) {
            printf("null");
            continue;
        }
        struct char_data *own = real_character(ch); /* a shape has no kills */
        printf("{\"most\":[%d,%d,%d],", GET_MAX_HIT(ch), GET_MAX_MOVE(ch), GET_MAX_MANA(ch));
        printf("\"waits\":%d,", !IS_PC(ch) ? ch->fight_delay : ch->desc ? ch->desc->wait : 0);
        printf("\"room\":%d,\"fights\":%d,\"attackers\":%d,\"holds\":%d,\"held_by\":%d,"
               "\"charges\":%d,\"leader\":%d,\"mount\":%d,\"rider\":%d,", room(ch->in_room),
               character(ch->specials.fighting), ch->attackers, character(ch->specials.binding),
               character(ch->specials.binded_by), character(ch->specials.charging),
               character(ch->master), character(MOUNTED(ch)), character(RIDDEN(ch)));
        printf("\"position\":%d,\"hit\":%d,\"mana\":%d,\"move\":%d,\"gold\":%d,\"bank\":%d,"
               "\"experience\":%lld,\"alignment\":%d,\"body\":%lu,\"flags\":%lu,"
               "\"affected\":[%lu,%lu],\"bonus\":%d,\"kills\":[%d,%d,%d],"
               "\"back\":[%d,%d,%d,%ld],\"conditions\":[%d,%d,%d],\"spells\":[", GET_POS(ch),
               GET_HIT(ch), GET_MANA(ch), GET_MOVE(ch), GET_GOLD(ch), GET_BANK(ch),
               (long long)GET_EXP(ch), GET_ALIGNMENT(ch), ch->specials.mob_act, ch->specials.flags,
               AFF_FLAGS(ch), AFF2_FLAGS(ch), ch->specials.bonus_attks,
               own->player.pkillinfo.count, own->player.pkillinfo.killed,
               (int)ch->player.pkillinfo.status, ch->res_info.valid, ch->res_info.clss,
               ch->res_info.level, ch->res_info.exp, GET_COND(ch, 0), GET_COND(ch, 1),
               GET_COND(ch, 2));
        int length = 0;
        for (struct affected_type *af = ch->affected; af; af = af->next)
            printf(length++ ? ",%d" : "%d", af->type);
        printf("],\"hates\":[");
        length = 0;
        for (int i = 0; i < characters; i++)
            if (who[i] && Hates(ch, who[i])) printf(length++ ? ",%d" : "%d", i);
        printf("],\"worn\":[");
        for (int i = 0; i < MAX_WEAR; i++)
            printf(i ? ",%d" : "%d", item(ch->equipment[i]));
        printf("],");
        put_items("carried", ch->carrying);
        putchar('}');
    }
    /* The list gets longer while it is told: what is in a corpse is first seen here. */
    printf("],\"items\":[");
    for (int i = 0; i < items; i++) {
        struct obj_data *obj = what[i];
        if (i) putchar(',');
        if (!obj || obj->gone) {
            printf("null");
            continue;
        }
        printf("{\"kind\":%d,\"beat\":%d,\"remains\":[%d,%d],",
               obj->item_number < 0 ? -1 : obj_index[obj->item_number].virt, obj->obj_flags.tick,
               obj->char_vnum, obj->obj_flags.sample_level);
        printf("\"type\":%d,\"values\":[%d,%d,%d,%d],\"wear\":%ld,\"extra\":%ld,\"weight\":%d,"
               "\"rent\":%d,\"timer\":%d,\"room\":%d,\"by\":%d,\"on\":%d,\"in\":%d,",
               obj->obj_flags.type_flag, obj->obj_flags.value[0], obj->obj_flags.value[1],
               obj->obj_flags.value[2], obj->obj_flags.value[3], (long)obj->obj_flags.wear_flags,
               (long)obj->obj_flags.extra_flags, obj->obj_flags.weight,
               obj->obj_flags.cost_per_day, obj->obj_flags.timer, room(obj->in_room),
               character(obj->carried_by), character(obj->equipped_by), item(obj->in_obj));
        printf("\"name\":");
        put_text(ss_data(obj->name));
        printf(",\"short\":");
        put_text(ss_data(obj->short_description));
        printf(",\"long\":");
        put_text(ss_data(obj->description));
        printf(",\"of\":");
        put_text(ss_data(obj->char_name));
        putchar(',');
        put_items("items", obj->contains);
        putchar('}');
    }
    printf("]}\n");
}

/* ---- The requests ---- */

static bool has_more;

static long next_number(void)
{
    char *word = strtok(0, " \n");
    has_more = word != 0;
    return word ? atol(word) : 0;
}

static long given(void)
{
    long n = next_number();
    if (!has_more) {
        fprintf(stderr, "a number is missing\n");
        exit(2);
    }
    return n;
}

static struct char_data *somebody(void)
{
    long n = given();
    if (n < 0 || n >= characters || !who[n]) {
        fprintf(stderr, "nobody is number %ld\n", n);
        exit(2);
    }
    return who[n];
}

static struct obj_data *something(void)
{
    long n = given();
    if (n < 0 || n >= items || !what[n]) {
        fprintf(stderr, "nothing is number %ld\n", n);
        exit(2);
    }
    return what[n];
}

static void start_again(void)
{
    /* Nothing of the last time is given back. */
    listener.player.trust = 0;
    GCMD_FLAGS(&listener) = 0;
    listener.log_flags = 0;
    forget_texts();
    for (int i = 0; i < characters; i++) hangs_up(i);
    /* All of them would be 40 MB. */
    memset(line, 0, characters * sizeof *line);
    character_list.first = character_list.last = 0;
    object_list.first = object_list.last = 0;
    combat_list = charging_list = combat_next_dude = charging_next_dude = 0;
    combatants = 0;
    for (int r = 0; r < rooms; r++) room_db[numbered(r)] = 0;
    field = -1;
    memset(&store, 0, sizeof store);
    store.number = STORE;
    room_db[STORE] = &store;
    rooms = characters = items = effects = choices = chosen = 0;
    in_steps = listening = false;
    CHAOS = PKILLABLE = 0;
    for (int kind = 0; kind < KINDS; kind++) mob_index[kind].proto = 0;
    more = 1;
    memset(fate, 0, sizeof fate);
    memset(falls, 0, sizeof falls);
    top_of_world = FIELD;
}

static void new_room(void)
{
    static char name[MOST][32];
    struct room_data *rp;
    CREATE(rp, struct room_data, 1);
    rp->number = FIRST_ROOM + rooms;
    sprintf(name[rooms], "Room %d", rooms);
    rp->name = name[rooms];
    rp->room_flags = given();
    rp->sector_type = given();
    room_db[FIRST_ROOM + rooms++] = rp;
}

static void is_a_field(void)
{
    struct room_data *rp = room_db[numbered(rooms - 1)];
    room_db[rp->number] = 0;
    field = rooms - 1;
    rp->number = FIELD;
    room_db[FIELD] = rp;
}

static void new_exit(void)
{
    struct room_direction_data *exit;
    CREATE(exit, struct room_direction_data, 1);
    struct room_data *rp = room_db[numbered(given())];
    rp->dir_option[given()] = exit;
    long to = given();
    exit->to_room = to < 0 ? NOWHERE : numbered(to);
    exit->exit_info = given();
}

static void new_character(void)
{
    struct char_data *ch;
    char name[16];

    CREATE(ch, struct char_data, 1);
    clear_char(ch);
    sprintf(name, "Body%d", characters);
    ch->player.name = ss_make(name);
    ch->player.short_descr = ss_make(name);
    ch->nr = -1;
    ch->abilities.str = ch->abilities.dex = ch->abilities.con = ch->abilities.intel = 12;
    GET_RACE(ch) = RACE_HUMAN;
    GET_HIT(ch) = ch->points.max_hit = 100;
    GET_MOVE(ch) = ch->points.max_move = 100;
    GET_MANA(ch) = ch->points.max_mana = 100;
    array_insert(&character_list, ch);
    who[characters++] = ch;
    /* Whoever has no class at all is a fault of its own to the server. */
    ch->player.clss = CLASS_WARRIOR;
    GET_LEVEL(ch, WARRIOR_LEVEL_IND) = 1;
    UpdateMaxLevel(ch);
    UpdateMinLevel(ch);
    char_to_room(ch, numbered(given()));
}

static void new_item(void)
{
    struct obj_data *obj = create_object();
    char name[16], words[24];
    sprintf(name, "thing%d", items);
    snprintf(words, sizeof words, "%s word", name);
    obj->name = ss_make(words);
    obj->short_description = ss_make(name);
    obj->item_number = obj->saved_number = NOTHING;
    obj->in_room = NOWHERE;
    obj->obj_flags.type_flag = given();
    for (int i = 0; i < 4; i++) obj->obj_flags.value[i] = given();
    obj->obj_flags.extra_flags = given();
    obj->obj_flags.cost_per_day = given();
    obj->obj_flags.weight = given();
    array_insert(&object_list, obj);
    item(obj);
}

/* The kinds that `record` makes are behind that of all other monsters. */
static void record(void)
{
    struct char_data *ch = somebody(), *proto;
    CREATE(proto, struct char_data, 1);
    AFF_FLAGS(proto) = given();
    proto->immune = given();
    proto->M_immune = given();
    proto->susc = given();
    ch->nr = 1 + character(ch);
    if (ch->nr >= KINDS) exit(2);
    mob_index[ch->nr].proto = proto;
}

static void takes_shape(void)
{
    struct char_data *body = somebody(), *own = somebody();
    char name[128];

    if (!own->skills) SpaceForSkills(own);
    SwitchStuff(own, body);
    char_from_room(own);
    char_to_room(own, STORE);
    push_character(own, body);
    snprintf(name, sizeof name, "%s %s", GET_IDENT(body), GET_IDENT(own));
    body->player.name = ss_make(name);
    becomes_a_shape(body);
    body->specials.flags = own->specials.flags;
    /* The spell makes the monster, and nobody has been in it who could have blocked a channel. */
    body->channels = 0;
}

static void learn(struct char_data *ch, int skill, long percent)
{
    if (!ch->skills) CREATE(ch->skills, struct char_skill_data, MAX_SKILLS);
    learns(ch, skill, percent);
}

static void be(void)
{
    struct char_data *ch = somebody();
    int n = character(ch);
    char *of = strtok(0, " \n");
    long value = given();

    if (!strcmp(of, "body")) {                                         /* ACT_* */
        ch->specials.mob_act = value;
        if (ch->nr < 0) ch->nr = 0;                                    /* a monster is of a kind */
    }
    else if (!strcmp(of, "flags")) ch->specials.flags = value;         /* PLR_* */
    else if (!strcmp(of, "affected")) AFF_FLAGS(ch) = value;           /* AFF_* */
    else if (!strcmp(of, "affected2")) AFF2_FLAGS(ch) = value;         /* AFF2_* */
    else if (!strcmp(of, "trust")) ch->player.trust = value;
    else if (!strcmp(of, "team")) team_variable(ch)->SetData(value);
    else if (!strcmp(of, "race")) GET_RACE(ch) = value;
    else if (!strcmp(of, "sex")) ch->player.sex = value;
    else if (!strcmp(of, "kind")) ch->nr = value;
    else if (!strcmp(of, "position")) GET_POS(ch) = value;
    else if (!strcmp(of, "hit")) GET_HIT(ch) = value;
    else if (!strcmp(of, "max_hit")) ch->points.max_hit = value;
    else if (!strcmp(of, "mana")) GET_MANA(ch) = value;
    else if (!strcmp(of, "max_mana")) ch->points.max_mana = value;
    else if (!strcmp(of, "move")) GET_MOVE(ch) = value;
    else if (!strcmp(of, "max_move")) ch->points.max_move = value;
    else if (!strcmp(of, "strength")) ch->abilities.str = value;
    else if (!strcmp(of, "strength_add")) ch->abilities.str_add = value;
    else if (!strcmp(of, "dexterity")) ch->abilities.dex = value;
    else if (!strcmp(of, "wits")) ch->abilities.intel = value;
    else if (!strcmp(of, "armor")) GET_AC(ch) = value;
    else if (!strcmp(of, "to_hit")) GET_HITROLL(ch) = value;
    else if (!strcmp(of, "to_damage")) GET_DAMROLL(ch) = value;
    else if (!strcmp(of, "dice")) ch->specials.damnodice = value;
    else if (!strcmp(of, "sides")) ch->specials.damsizedice = value;
    else if (!strcmp(of, "attack")) {                                  /* TYPE_*, by a form */
        struct affected_type form;

        memset(&form, 0, sizeof form);
        form.type = SKILL_FORM;
        affect_from_char(ch, SKILL_FORM);
        if (value) {
            affect_to_char(ch, &form);
            ch->affected->bare_hands = value;
        }
    }
    else if (!strcmp(of, "attacks")) ch->mult_att = value;
    else if (!strcmp(of, "bonus")) ch->specials.bonus_attks = value;
    else if (!strcmp(of, "attackers")) ch->attackers = value;
    else if (!strcmp(of, "alignment")) GET_ALIGNMENT(ch) = value;
    else if (!strcmp(of, "experience")) GET_EXP(ch) = value;
    else if (!strcmp(of, "gold")) GET_GOLD(ch) = value;
    else if (!strcmp(of, "bank")) GET_BANK(ch) = value;
    else if (!strcmp(of, "drunk")) GET_COND(ch, DRUNK) = value;
    else if (!strcmp(of, "full")) GET_COND(ch, FULL) = value;
    else if (!strcmp(of, "quenched")) GET_COND(ch, THIRST) = value;
    else if (!strcmp(of, "weight")) GET_WEIGHT(ch) = value;
    else if (!strcmp(of, "channels")) ch->channels = value;            /* those that they block */
    else if (!strcmp(of, "murdered")) real_character(ch)->player.pkillinfo.status = value;
    else if (!strcmp(of, "wimpy")) GET_WIMPY(ch) = value;
    else if (!strcmp(of, "immune")) ch->M_immune = value;              /* IMM_* */
    else if (!strcmp(of, "resists")) ch->immune = value;
    else if (!strcmp(of, "suffers")) ch->susc = value;
    else if (!strcmp(of, "held_back")) { WAIT_STATE(ch, value); }
    else if (!strcmp(of, "home")) GET_HOME(ch) = value < 0 ? 1 : numbered(value);
    else if (!strcmp(of, "town")) GET_HOME(ch) = value;                /* any room, by its number */
    else if (!strcmp(of, "class")) {                                   /* and level_N */
        ch->player.clss = value;
    } else if (!strncmp(of, "level_", 6)) {
        GET_LEVEL(ch, atoi(of + 6)) = value;
        UpdateMaxLevel(ch);
        UpdateMinLevel(ch);
    } else if (!strncmp(of, "skill_", 6)) learn(ch, atoi(of + 6), value);
    else if (!strcmp(of, "connected")) {
        ch->desc = value ? &line[n] : 0;
        if (value) line[n].character = ch;
    }
    else if (!strcmp(of, "listens")) {
        ch->desc = &line[n];
        line[n].character = ch;
        list_insert(&descriptor_list, &line[n].link);
        listening = true;
    }
    else if (!strcmp(of, "flees")) fate[n].flees = value;
    else if (!strncmp(of, "does_", 5)) fate[n].does[atoi(of + 5)] = value;
    else if (!strcmp(of, "clear")) fate[n].clear = value;
    else if (!strcmp(of, "dozes")) fate[n].dozes = value;
    else if (!strcmp(of, "sees")) fate[n].sees = value;
    else if (!strcmp(of, "dies")) fate[n].dies = value;
    else if (!strcmp(of, "survives")) fate[n].survives = value;
    else if (!strcmp(of, "unsaved")) fate[n].unsaved = value;
    else if (!strcmp(of, "loots")) fate[n].loots = value;
    else {
        fprintf(stderr, "nobody can be %s\n", of);
        exit(2);
    }
}

static void affect(struct char_data *ch, int spell, int on = 0, long by = 0, long flags = 0)
{
    struct affected_type af;
    memset(&af, 0, sizeof af);
    af.type = spell;
    af.duration = 10;
    af.location = on;
    af.modifier = by;
    af.bitvector = flags;
    affect_to_char(ch, &af);
}

static void apply(struct obj_data *obj)
{
    for (int i = 0; i < MAX_OBJ_AFFECT; i++)
        if (obj->affected[i].location == APPLY_NONE) {
            obj->affected[i].location = given();
            obj->affected[i].modifier = given();
            return;
        }
    exit(2);
}

static bool sets(const char *kind)
{
    if (!strcmp(kind, "new")) start_again();
    else if (!strcmp(kind, "mprog")) {
        listener.player.trust = 1;
        GCMD_FLAGS(&listener) = GCMD_GEN;
        listener.log_flags = LOG_MPROG;
    }
    else if (!strcmp(kind, "room")) new_room();
    else if (!strcmp(kind, "field")) is_a_field();
    else if (!strcmp(kind, "exit")) new_exit();
    else if (!strcmp(kind, "character")) new_character();
    else if (!strcmp(kind, "item")) new_item();
    else if (!strcmp(kind, "be")) be();
    else if (!strcmp(kind, "record")) record();
    else if (!strcmp(kind, "shape")) takes_shape();
    else if (!strcmp(kind, "effect")) {
        struct char_data *ch = somebody();
        affect(ch, given());
    } else if (!strcmp(kind, "under")) {
        struct char_data *ch = somebody();
        int spell = given(), on = given();
        long by = given();
        affect(ch, spell, on, by, given());
    } else if (!strcmp(kind, "apply")) apply(something());
    else if (!strcmp(kind, "carry")) {
        struct obj_data *obj = something();
        if (obj->in_room != NOWHERE) obj_from_room(obj);
        obj_to_char(obj, somebody());
    } else if (!strcmp(kind, "wear")) {
        struct obj_data *obj = something();
        struct char_data *ch = somebody();
        /* Without equip_char, which is about who may wear what. */
        int slot = given();
        ch->equipment[slot] = obj;
        obj->equipped_by = ch;
        obj->eq_pos = slot;
    } else if (!strcmp(kind, "arm")) {
        struct obj_data *obj = something();
        struct char_data *ch = obj->carried_by;
        obj_from_char(obj);
        raw_equip(ch, obj, given());
    } else if (!strcmp(kind, "fall")) {
        struct obj_data *obj = something();
        obj_to_room(obj, numbered(given()));
    } else if (!strcmp(kind, "put")) {
        struct obj_data *obj = something();
        obj_to_obj(obj, something());
    } else if (!strcmp(kind, "called")) {
        struct char_data *ch = somebody();
        char *title = strtok(0, "\n");
        if (!title) exit(2);
        ss_free(ch->player.title);
        ch->player.title = ss_make(title);
    } else if (!strcmp(kind, "known")) {
        struct char_data *ch = somebody();
        char *name = strtok(0, " \n");
        if (!name) exit(2);
        ss_free(ch->player.name);
        ch->player.name = ss_make(name);
    } else if (!strcmp(kind, "loose")) {
        GET_OBJ_WEAR(something()) |= ITEM_TAKE;
    } else if (!strcmp(kind, "kept")) {
        something()->obj_flags.no_loot = 1;
    } else if (!strcmp(kind, "falls")) {
        falls[item(something())] = true;
    } else if (!strcmp(kind, "folder")) {
        char *path = strtok(0, " \n");
        if (!path || chdir(path)) exit(2);
        has_folder = true;
    } else if (!strcmp(kind, "deaths")) {
        char *path = strtok(0, " \n");
        if (!path) exit(2);
        boot_objects(path);
        is_whole_death = true;
    } else if (!strcmp(kind, "chaos")) CHAOS = given();
    else if (!strcmp(kind, "killable")) PKILLABLE = given();
    else if (!strcmp(kind, "aims")) {
        struct char_data *ch = somebody();
        set_fighting(ch, somebody());
    } else if (!strcmp(kind, "follow")) {
        struct char_data *ch = somebody();
        silent = true;
        add_follower(ch, somebody(), 1);
        silent = false;
    } else if (!strcmp(kind, "mount")) {
        struct char_data *ch = somebody();
        MOUNTED(ch) = somebody();
        RIDDEN(MOUNTED(ch)) = ch;
    } else if (!strcmp(kind, "hate")) {
        struct char_data *ch = somebody();
        silent = true;
        AddHated(ch, somebody());
        silent = false;
    } else if (!strcmp(kind, "hold")) {
        struct char_data *ch = somebody();
        ch->specials.binding = somebody();
        ch->specials.binding->specials.binded_by = ch;
    } else if (!strcmp(kind, "choices")) {
        choices = chosen = 0;
        for (long n = next_number(); has_more; n = next_number()) {
            if (choices == MOST) exit(3);
            choice[choices++] = n;
        }
    } else if (!strcmp(kind, "then")) {
        effect[effects].after = given();
        effect[effects].gone = !strcmp(strtok(0, " \n"), "gone");
        effect[effects].who = given();
        effect[effects].room = effect[effects].gone ? 0 : given();
        effects++;
    } else if (!strcmp(kind, "go")) {
        struct char_data *ch = somebody();
        char_from_room(ch);
        char_to_room(ch, numbered(given()));
    } else if (!strcmp(kind, "steps")) in_steps = true;
    else return false;
    return true;
}

/* ---- A round, turn by turn ---- */

static int has_turn;
static char *request;
static size_t request_size;

static bool plays(const char *kind);

static char *next_request(void)
{
    fflush(stdout);
    return getline(&request, &request_size, stdin) > 0 ? strtok(request, " \n") : 0;
}

static void noted_of(const char *what, const char *name)
{
    /* new_character has given them names with their numbers. */
    if (!strcmp(what, "perform_violence - pv_is_fighting: %s")) sscanf(name, "Body%d", &has_turn);
}

static void noted(const char *what)
{
    if (!in_steps || strcmp(what, "pv_is_fighting - end")) return;
    turn = has_turn;
    printf("],\"answer\":0,");
    everything();
    /* The round that is going on is the only one. */
    in_steps = false;
    for (char *kind = next_request(); !kind || strcmp(kind, "on"); kind = next_request())
        if (!kind || !strcmp(kind, "round") || !(sets(kind) || plays(kind))) {
            fprintf(stderr, "no such request in a round: %s\n", kind ? kind : "");
            exit(2);
        }
    in_steps = true;
    turn = -1;
    events = 0;
    printf("{\"events\":[");
}

/* The hour of a corpse has come, and it is the last. */
static void dissolve(struct obj_data *obj)
{
    object_event *last;
    CREATE(last, object_event, 1);
    last->object = obj;
    obj->obj_flags.timer = 1;
    pc_corpse_timer(last, 0);
}

/* What strength adds to a blow, by its step, and how often a backstab counts, by the level. */
static void tables(void)
{
    for (int i = 0; i < 31; i++) {
        event("strength");
        printf(",%d,%d", i, str_app[i].todam);
        done();
    }
    for (int i = 0; i < ABS_MAX_LVL; i++) {
        event("backstab");
        printf(",%d,%d", i, backstab_mult[i]);
        done();
    }
}

static bool plays(const char *kind)
{
    char name[MAX_INPUT_LENGTH];
    struct char_data *ch = 0, *other = 0;
    struct obj_data *thing = 0;
    long n = 0, type = 0, range = 0;
    bool answers = false;

    /* All that it takes is read before anything is written. */
    if (!strcmp(kind, "blow")) { ch = somebody(); other = somebody(); type = given(); }
    else if (!strcmp(kind, "throw")) { ch = somebody(); other = somebody(); type = given(); }
    else if (!strcmp(kind, "damage") || !strcmp(kind, "missile") || !strcmp(kind, "aura")) {
        ch = somebody(); other = somebody(); n = given(); type = given();
    } else if (!strcmp(kind, "shot")) {
        ch = somebody(); other = somebody(); thing = something(); n = given(); range = given();
    } else if (!strcmp(kind, "start") || !strcmp(kind, "charge") || !strcmp(kind, "shoot")
               || !strcmp(kind, "paralyze") || !strcmp(kind, "bash")
               || !strcmp(kind, "last") || !strcmp(kind, "pass")
               || !strcmp(kind, "consider") || !strcmp(kind, "eye")) {
        ch = somebody(); other = somebody();
    }
    else if (!strcmp(kind, "skill")) { ch = somebody(); other = somebody(); type = given(); }
    else if (!strcmp(kind, "pick") || !strcmp(kind, "gain") || !strcmp(kind, "heals")) {
        ch = somebody();
        n = given();
    }
    else if (!strcmp(kind, "oneself")) { ch = somebody(); n = given(); type = given(); }
    else if (!strcmp(kind, "poison")) n = given();
    else if (!strcmp(kind, "take")) { thing = something(); ch = somebody(); }
    else if (!strcmp(kind, "dissolve") || !strcmp(kind, "end")) thing = something();
    else if (!strcmp(kind, "stop") || !strcmp(kind, "die") || !strcmp(kind, "trap") || !strcmp(kind, "leave")
             || !strcmp(kind, "regenerate")
             || !strcmp(kind, "cure") || !strcmp(kind, "halt")
             || !strcmp(kind, "stun") || !strcmp(kind, "unseat")
             || !strcmp(kind, "run")
             || !strcmp(kind, "burst")) ch = somebody();
    else if (strcmp(kind, "round") && strcmp(kind, "hour") && strcmp(kind, "restart")
             && strcmp(kind, "see") && strcmp(kind, "tables")) return false;

    events = 0;
    printf("{\"events\":[");
    if (!strcmp(kind, "blow")) hit(ch, other, type);
    else if (!strcmp(kind, "throw")) MissileHit(ch, other, type);
    else if (!strcmp(kind, "aura")) {
        answers = true;
        about_number("aura", other, DamageTrivia(ch, other, n, type) > 0);
        n = damage(ch, other, n, type);
    }
    else if (!strcmp(kind, "damage")) { answers = true; n = damage(ch, other, n, type); }
    else if (!strcmp(kind, "missile")) { answers = true; n = MissileDamage(ch, other, n, type); }
    else if (!strcmp(kind, "shot")) {
        /* do_fire and do_throw have taken it from them. */
        for (int on = 0; on < MAX_WEAR; on++)
            if (ch->equipment[on] == thing) unequip_char(ch, on);
        if (thing->carried_by) obj_from_char(thing);
        range_hit(ch, other, thing, n, range);
    }
    else if (!strcmp(kind, "oneself")) hurt_oneself(ch, n, type);
    else if (!strcmp(kind, "shoot")) shoot(ch, other);
    else if (!strcmp(kind, "round")) perform_violence(0);
    else if (!strcmp(kind, "poison")) drain_life_pulse(n);
    else if (!strcmp(kind, "start")) set_fighting(ch, other);
    else if (!strcmp(kind, "stop")) stop_fighting(ch);
    else if (!strcmp(kind, "last")) {
        for (int i = 0; i < characters; i++)
            if (who[i] && who[i] != other && who[i]->specials.fighting == ch)
                stop_fighting(who[i]);
    }
    else if (!strcmp(kind, "pass")) {
        trans_fights(ch, other);
        leave_the_world(ch);
    }
    else if (!strcmp(kind, "regenerate")) {
        char nothing[] = "";
        answers = regenerator(ch, 0, 0, nothing, SPEC_IDLE);
    }
    else if (!strcmp(kind, "charge")) start_charging(ch, other, 0);
    else if (!strcmp(kind, "halt")) stop_charging(ch);
    else if (!strcmp(kind, "die")) die(ch);
    else if (!strcmp(kind, "trap")) do_death_trap(ch);
    else if (!strcmp(kind, "cure")) spell_cure_light(1, ch, 0, ch, 0);
    else if (!strcmp(kind, "gain")) gain_exp(ch, n);
    else if (!strcmp(kind, "heals")) gain_exp_heal(ch, n);
    else if (!strcmp(kind, "paralyze")) spell_paralyze(1, ch, 0, other, 0);
    else if (!strcmp(kind, "stun")) stun(ch);
    else if (!strcmp(kind, "run")) {
        char nowhere[] = "";
        do_flee(ch, nowhere, 0);
    }
    else if (!strcmp(kind, "bash")) {
        char nobody[] = "";
        if (!ch->specials.fighting) set_fighting(ch, other);
        do_bash(ch, nobody, 157);
    } else if (!strcmp(kind, "consider") || !strcmp(kind, "skill")) {
        strcpy(name, GET_NAME(other));
        if (!strcmp(kind, "consider")) do_consider(ch, name, 0);
        else if (type == SKILL_THRUST) do_thrust(ch, name, 0);
        else if (type == SKILL_PINCH) do_pinch(ch, name, 0);
        else if (type == SKILL_STUN) do_stun(ch, name, 0);
        else if (type == SKILL_HEROIC_RESCUE) do_heroic_rescue(ch, name, 0);
        else exit(2);
    } else if (!strcmp(kind, "unseat")) Dismount(ch, MOUNTED(ch), POSITION_SITTING);
    else if (!strcmp(kind, "eye")) {
        char nothing[] = "";
        if (!ch->specials.fighting) set_fighting(ch, other);
        StatTeller(ch, 0, 0, nothing, SPEC_FIGHT);
    } else if (!strcmp(kind, "burst")) {
        char door[] = "door north";
        do_doorbash(ch, door, 397);
    }
    else if (!strcmp(kind, "leave")) leave_the_world(ch);
    else if (!strcmp(kind, "hour")) pass_hour();
    else if (!strcmp(kind, "tables")) tables();
    else if (!strcmp(kind, "take")) { obj_from_obj(thing); obj_to_char(thing, ch); }
    else if (!strcmp(kind, "dissolve")) dissolve(thing);
    else if (!strcmp(kind, "end")) extract_obj(thing);
    else if (!strcmp(kind, "restart")) loadcorpse();
    else if (!strcmp(kind, "pick")) {
        answers = true;
        n = character(n == 0 ? FindVictim(ch) : n == 1 ? FindMetaVictim(ch) : FindAnAttacker(ch));
    }
    if (listener.log_flags == LOG_MPROG) {
        char text[MAX_STRING_LENGTH];
        while (get_from_q(&ear.output, text, sizeof text)) told("mprog", -1, text);
    }
    printf("],\"answer\":%ld,", answers ? n : 0);
    everything();
    effects = 0;
    return true;
}

int main(void)
{
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    CREATE(mob_index, struct index_data, KINDS);
    CREATE(obj_index, struct index_data, 2);
    top_of_mobt = 99;
    top_of_objt = 1;
    /* No item of a file is of these kinds: there is no file to read them from. */
    for (int i = 0; i < 2; i++) obj_index[i].virt = 65536 + i;
    CREATE(zone_table, struct zone_data, 1);
    zone_table[0].name = strdup("A zone");
    for (int i = 0; i < 100; i++) {
        mob_index[i].virt = i;
        mob_index[i].func = told_special;
    }
    clear_char(&listener);
    listener.player.name = listener.player.short_descr = ss_make("Listener");
    listener.desc = &ear;
    ear.character = &listener;
    list_insert(&descriptor_list, &ear.link);
    load_messages();
    assign_spell_pointers();
    assign_max_race_attributes();

    for (char *kind = next_request(); kind; kind = next_request()) {
        if (!(sets(kind) || plays(kind))) {
            fprintf(stderr, "no such request: %s\n", kind);
            return 2;
        }
        if (rooms == MOST || characters == MOST || effects == MOST) return 3;
    }
    return 0;
}
