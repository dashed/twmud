/* What monsters do by themselves in the C++ server: this program is linked with the server's own
 * objects (compile::driver). It reads a request from each line: those of land.h, and
 *
 *   shut ROOM DIRECTION FLAGS a way out of the room has other flags from now on (EX_*)
 *   moves C ROOM              char_from_room and char_to_room
 *   trail FROM who|to N DEPTH FLAGS
 *                             path_to_char or path_to_room; the answer is where it leads, and each
 *                             step with its room and direction, or "none"
 *   next ROOM                 path_dir, from this room on that trail: a direction, or -1 and the
 *                             trail is no more
 *   peace 0|1                 whether there are peaceful rooms: PeacefulFlag
 *   fights C D                C fights D from now on, or nobody, with -1
 *   kneels C NAME             do_track by an ordinary name
 *   stops C                   a program tells C to stop tracking
 *   sends C SCRIPT            a program sends C after an item or to a room
 *   hunts C D                 SetHunting
 *   seeks C ROOM TURNS        C follows a trail to this room, as programs have it
 *   tracks C COMMAND NAME     do_mptrackgo, by the number of the command and what is typed behind it
 *   turn C                    MobHunt
 *   humanoid C                IsHumanoid
 *   hunters                   where everybody is, and what trail they follow, a line for each, and how
 *                             they are; the doors; who did what to whom since the last time; what was
 *                             read and logged; and an empty line
 *   follow C LEADER, charm C LEADER
 *                             as in company.h
 *   procedure C 0|1           there is a procedure for the kind of C, and this is what it returns
 *   blows 0|1                 whoever strikes fights from then on, and whom they strike, if awake
 *   seed N                    srandom
 *   activity PULSE            check_mobile_activity
 *   draw                      the answer is the next random number, from 0 to 1023
 *   when DEED C N WHO... REQUEST;REQUEST...
 *                             these requests, any of those that answer "done", are carried out the next
 *                             time that C does this, if the N others are there then. DEED is "struck",
 *                             "stabbed", "fled", "procedure", "programs", "remembered",
 *                             "arrived" or "died", in a room that kills
 *   unplanned                 what "when" has asked for and has not happened will not happen
 *   kinds N                   there are N kinds of monsters; their numbers follow from 1
 *   connect C                 C reads from now on
 *   feels C hate|fear D       AddHated or AddFeared
 *   forgets C hate|fear D     RemHated or RemFeared
 *   dislikes C hate|fear WHAT WHICH
 *                             AddHatred or AddFears: OP_*, and the number for it
 *   forgiven C                DeleteHatreds and DeleteFears, as after a death
 *   leaves C                  extract_char, after C has lost the link
 *   returns C ROOM NAMES SHORT
 *                             somebody else in memory, who is C from now on
 *   over                      the pulse is over: free_the_gone
 *   casts C                   magic_user, the procedure of many mages, has its turn with C; the answer
 *                             is what it returns
 *   feelings                  what everybody feels, a line for each; what was read; and an empty line
 *
 * and those of abilities.h.
 *
 * All others answer "done". */

#define main server_main
#include "main.c"
#undef main
#include "draws.h"

#include "act.h"
#include "fight.h"
#include "skills.h"
#include "mobprog2.h"
#include "varfunc.h"
#include "opinion.h"
#include "spec.h"
#include "track.h"
#include "utility.h"
#include "land.h"
#include "listeners.h"
#include "company.h"

/* ---- What other parts of the server do for a monster ---- */

/* A fight, a flight and the like are not what this is about: only that they begin, and what may come
 * of them. */
static struct { const char *what; int who, whom; } deed[16 * MOST];
static int deeds;
static bool blows_land;

/* What is carried out when somebody does something. */
static struct { const char *what; int who, needs, need[4]; char *request; } plan[MOST];
static int plans;

static bool happens(char *kind);

/* What comes of it. */
static void comes_of(const char *what, int c)
{
    for (int p = 0; p < plans; p++) {
        char *request = plan[p].request;
        bool all_there = true;

        if (!request || plan[p].who != c || strcmp(plan[p].what, what)) continue;
        plan[p].request = 0;
        for (int n = 0; n < plan[p].needs; n++) all_there &= who[plan[p].need[n]] != 0;
        for (char *one; all_there && (one = strsep(&request, ";"));) {
            char *kind = strtok(one, " \n");
            if (!happens(kind) && !land_happens(kind)) exit(2);
        }
    }
}

static void did(const char *what, struct char_data *ch, struct char_data *whom = 0)
{
    int c = character(ch);

    if (deeds == 16 * MOST) exit(3);
    deed[deeds].what = what;
    deed[deeds].who = c;
    deed[deeds++].whom = character(whom);
    comes_of(what, c);
}

/* Whoever goes gets tired, also by a way that leads back into the same room. */
static int goes(struct char_data *ch, int direction, int opens)
{
    int c = character(ch), before = GET_MOVE(ch);
    int went = go_direction(ch, direction, opens);

    if (!ch->gone && !ch->master && GET_MOVE(ch) < before) comes_of("arrived", c);
    return went;
}

/* set_fighting, but whoever hides or sneaks still does so. */
static void begin_fight(struct char_data *ch, struct char_data *victim)
{
    unsigned long own = AFF_FLAGS(ch), others = AFF_FLAGS(victim);
    unsigned long ways = ch->specials.mob_act;

    AFF_FLAGS(ch) = AFF_FLAGS(victim) = 0;
    set_fighting(ch, victim);
    AFF_FLAGS(ch) = own;
    AFF_FLAGS(victim) = others;
    ch->specials.mob_act = ways;
}

static void strike(struct char_data *ch, struct char_data *victim, int type)
{
    /* HitCheckDeny: nobody fights themselves. */
    if (blows_land && ch != victim) {
        if (!ch->specials.fighting) begin_fight(ch, victim);
        if (!victim->specials.fighting && AWAKE(victim)) begin_fight(victim, ch);
    }
    did(type == SKILL_BACKSTAB ? "stabbed" : "struck", ch, victim);
}

static void flees(struct char_data *ch, const char *, int) { did("fled", ch); }

static void runs_programs(struct char_data *ch) { did("programs", ch); }

static void runs_more_programs(struct char_data *) {}

static void remembers(struct char_data *ch) { did("remembered", ch); }

/* extract_char, after they have lost the link. */
static void is_gone(int c)
{
    struct char_data *ch = who[c];

    if (ch->desc) ch->desc->character = 0;
    ch->desc = 0;
    extract_char(ch);
    who[c] = 0;
}

/* What such a room does to them has a part of its own: here they are only gone. */
static void dies(struct char_data *ch)
{
    did("died", ch);
    is_gone(character(ch));
}

static int answers[MOST];

static int procedure(void *me, struct char_data *, int, char *, int type)
{
    struct char_data *ch = (struct char_data *)me;
    int answer = answers[ch->nr];

    /* It is asked for each command as well, such as that of somebody who walks. */
    if (type != SPEC_IDLE) return 0;
    did("procedure", ch);
    return answer;
}

/* What was logged: a text each. */
static char *logged[MOST];
static int logs;

static void to_log(const char *text)
{
    if (logs == MOST) exit(3);
    logged[logs++] = strdup(text);
}

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_mobact
#define special_affect_type special_affect_type_for_mobact
#define specialaffects specialaffects_for_mobact
#define attack_hit_type attack_hit_type_for_mobact
#define hit(ch, victim, type) strike(ch, victim, type)
#define go_direction goes
#define do_flee flees
#define mprog_random_trigger runs_programs
#define mprog_random_trigger2 runs_more_programs
#define mprog_run_acts remembers
#define log_msg to_log
#include "mobact.c"
#undef log_msg
#undef mprog_run_acts
#undef mprog_random_trigger2
#undef mprog_random_trigger
#undef do_flee
#undef go_direction
#undef hit
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element
#define ban_list_element ban_list_element_for_moving
#define special_affect_type special_affect_type_for_moving
#define specialaffects specialaffects_for_moving
#define attack_hit_type attack_hit_type_for_moving
#define do_death_trap dies
#include "act.move.c"
#undef do_death_trap
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element

#define ban_list_element ban_list_element_for_engine
#define special_affect_type special_affect_type_for_engine
#define specialaffects specialaffects_for_engine
#define attack_hit_type attack_hit_type_for_engine
#include "spelltab.h"
/* What an ability does is noted in abilities.h, which also asks the engine for more than its turn. */
static const struct spell_info *about_to;
static void sets_off(struct char_data *ch, struct char_data *victim);
#define do_abilities uses_engine
#define pre_call_pointer pre_call_pointer ? (about_to = ability, sets_off) : sets_off
#include "engine.c"
#undef pre_call_pointer
#undef do_abilities
#include "abilities.h"
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element

/* ---- Rooms ---- */

static struct room_data *a_room(void) { return real_roomp(first_room + number()); }

static void shut(void)
{
    struct room_data *rp = a_room();
    long direction = number();

    rp->dir_option[direction]->exit_info = number();
}

static void moves(void)
{
    struct char_data *ch = who[number()];

    char_from_room(ch);
    char_to_room(ch, first_room + number());
}

/* ---- Trails ---- */

static track_path *path;

static void print_steps(const track_path *path)
{
    for (int i = 0; i < path->count; i++)
        printf(" %ld %d", (long)path->moves[i].room_nr - first_room, path->moves[i].dir);
}

static void trail(void)
{
    long from = first_room + number();
    bool somebody = !strcmp(word(), "who");
    long n = number(), depth = number(), flags = number();

    path_kill(path);
    path = somebody ? path_to_char(from, who[n], depth, flags)
                    : path_to_room(from, first_room + n, depth, flags);
    if (path) {
        printf("%ld", (long)path->dest - first_room);
        print_steps(path);
        putchar('\n');
    }
    else puts("none");
}

static void next(void)
{
    int direction = path ? path_dir(first_room + number(), path) : -1;

    printf("%d\n", direction);
    if (direction < 0) {
        path_kill(path);
        path = 0;
    }
}

/* ---- Hunters ---- */

static void fights(void)
{
    struct char_data *ch = who[number()];
    long whom = number();

    if (ch->specials.fighting) stop_fighting(ch);
    if (whom >= 0) begin_fight(ch, who[whom]);
}

static void hunts(void)
{
    struct char_data *ch = who[number()];

    SetHunting(ch, who[number()]);
}

static void seeks(void)
{
    struct char_data *ch = who[number()];
    long room = first_room + number();

    path_kill(ch->hunt_info);
    ch->hunt_info = path_to_room(ch->in_room, room, MAX_ROOMS, HUNT_THRU_DOORS | HUNT_GLOBAL);
    ch->persist = number();
}

static void tracks(void)
{
    struct char_data *ch = who[number()];
    long command = number();

    do_mptrackgo(ch, text(), command);
}

static void kneels(void)
{
    struct char_data *ch = who[number()];
    do_track(ch, text(), 0);
}

/* Have the actual interpreter give the order. Only the test zone has
 * this one function, for just this step. */
static void orders(bool stop)
{
    struct char_data *ch = who[number()];
    struct zone_data *zone = &zone_table[real_roomp(ch->in_room)->zone];
    if (zone->zoneprogs2) abort();
    Function call;
    char name[] = "track_prog", arg[] = "hunter", value[] = "$t";
    char words[] = "StopTracking(hunter)\nreturn 1";
    call.SetName(name);
    call.SetCode(stop ? words : text());
    call.NumArgs = 1;
    call.Arg[0].SetName(arg);
    call.Arg[0].SetData(value);
    call.InitArg[0] = 0;
    zone->zoneprogs2 = &call;
    int ran = zprog_track_trigger(ch);
    zone->zoneprogs2 = 0;
    if (!ran || (stop && (ch->hunt_info || ch->persist))) abort();
}

static void hunters(void)
{
    for (int c = 0; c < characters; c++) {
        const struct char_data *ch = who[c];

        if (!ch) continue;
        printf("%d in %ld roams %d", c, ch->in_room == NOWHERE ? -1 : (long)ch->in_room - first_room,
               !!IS_SET(ch->specials.mob_act, ACT_ROAM));
        if (ch->hunt_info) {
            printf(" hunts %d to %ld for %d by", character(ch->hunt_info->victim),
                   (long)ch->hunt_info->dest - first_room, ch->persist);
            print_steps(ch->hunt_info);
        } else {
            printf(" idle %d", ch->persist);
        }
        putchar('\n');
    }
    for (int c = 0; c < characters; c++) {
        const struct char_data *ch = who[c];

        if (ch)
            printf("%d is %d alignment %d ways %lu fights %d follows %d\n", c, GET_POS(ch),
                   GET_ALIGNMENT(ch), (unsigned long)ch->specials.mob_act & ~(unsigned long)ACT_ISNPC,
                   character(ch->specials.fighting), character(ch->master));
    }
    for (int r = 0; r < rooms; r++)
        for (int d = 0; d < 6; d++) {
            const struct room_direction_data *exit = room_db[first_room + r]->dir_option[d];

            if (exit) printf("door %d %d %d\n", r, d, exit->exit_info);
        }
    for (int d = 0; d < deeds; d++)
        printf("%s %d %d\n", deed[d].what, deed[d].who, deed[d].whom);
    deeds = 0;
    for (int l = 0; l < logs; l++) {
        printf("log ");
        put_text(logged[l]);
        putchar('\n');
        free(logged[l]);
    }
    logs = 0;
    listeners_print();
    putchar('\n');
}

/* ---- Hatred and fear ---- */

/* As boot_world has it: the first kind is entry 0. */
static void kinds(void)
{
    top_of_mobt = number() - 1;
    CREATE(mob_index, struct index_data, top_of_mobt + 1);
    for (int i = 0; i <= top_of_mobt; i++) mob_index[i].virt = i + 1;
}

/* Whether it is hatred. Else it is fear. */
static bool is_hatred(void) { return !strcmp(word(), "hate"); }

static void feels(void)
{
    struct char_data *ch = who[number()];

    (is_hatred() ? AddHated : AddFeared)(ch, who[number()]);
}

static void forgets(void)
{
    struct char_data *ch = who[number()];

    (is_hatred() ? RemHated : RemFeared)(ch, who[number()]);
}

static void dislikes(void)
{
    struct char_data *ch = who[number()];
    bool hatred = is_hatred();
    long what = number();

    (hatred ? AddHatred : AddFears)(ch, what, number());
}

static void forgiven(void)
{
    struct char_data *ch = who[number()];

    DeleteHatreds(ch);
    DeleteFears(ch);
}

static void returns(void)
{
    int all = characters;

    characters = number();
    new_character();
    characters = all;
}

/* The one who came last first, and -1 for whoever is away. */
static void print_people(const struct char_list *one)
{
    for (; one; one = one->next) {
        printf(" %d:", character(one->op_ch));
        put_text(one->name);
    }
}

static void feelings(void)
{
    for (int c = 0; c < characters; c++) {
        struct char_data *ch = who[c];

        if (!ch) continue;
        printf("%d hateful %d", c, !!IS_SET(ch->specials.mob_act, ACT_HATEFUL));
        print_people(ch->hates.clist);
        printf(" afraid %d", !!IS_SET(ch->specials.mob_act, ACT_AFRAID));
        print_people(ch->fears.clist);
        for (int d = 0; d < characters; d++)
            if (who[d]) printf(" %d%d", !!Hates(ch, who[d]), !!Fears(ch, who[d]));
        putchar('\n');
    }
    listeners_print();
    putchar('\n');
}

/* ---- Turns ---- */

static void has_procedure(void)
{
    struct char_data *ch = who[number()];

    mob_index[ch->nr].func = procedure;
    answers[ch->nr] = number();
}

static void when(void)
{
    int p = plans++;

    if (p == MOST) exit(3);
    plan[p].what = strdup(word());
    plan[p].who = number();
    plan[p].needs = number();
    for (int n = 0; n < plan[p].needs; n++) plan[p].need[n] = number();
    plan[p].request = strdup(strtok(0, "\n"));
}

SPECIAL(magic_user);

extern struct char_data *combat_list, *combat_next_dude;

static void forget(void)
{
    event_init();
    listeners_forget();
    path = 0;
    deeds = plans = logs = 0;
    blows_land = false;
    combat_list = combat_next_dude = 0;
}

/* The requests that answer "done". */
static bool happens(char *kind)
{
    if (!strcmp(kind, "shut")) shut();
    else if (!strcmp(kind, "moves")) moves();
    else if (!strcmp(kind, "peace")) PeacefulFlag = number();
    else if (!strcmp(kind, "fights")) fights();
    else if (!strcmp(kind, "hunts")) hunts();
    else if (!strcmp(kind, "seeks")) seeks();
    else if (!strcmp(kind, "tracks")) tracks();
    else if (!strcmp(kind, "kneels")) kneels();
    else if (!strcmp(kind, "stops")) orders(true);
    else if (!strcmp(kind, "sends")) orders(false);
    else if (!strcmp(kind, "turn")) MobHunt(who[number()]);
    else if (!strcmp(kind, "kinds")) kinds();
    else if (!strcmp(kind, "connect")) listeners_connect();
    else if (!strcmp(kind, "feels")) feels();
    else if (!strcmp(kind, "forgets")) forgets();
    else if (!strcmp(kind, "dislikes")) dislikes();
    else if (!strcmp(kind, "forgiven")) forgiven();
    else if (!strcmp(kind, "leaves")) is_gone(number());
    else if (!strcmp(kind, "returns")) returns();
    else if (!strcmp(kind, "over")) free_the_gone();
    else if (!strcmp(kind, "follow")) company_follow();
    else if (!strcmp(kind, "charm")) company_charm();
    else if (!strcmp(kind, "procedure")) has_procedure();
    else if (!strcmp(kind, "blows")) blows_land = number();
    else if (!strcmp(kind, "seed")) srandom(number());
    else if (!strcmp(kind, "activity")) check_mobile_activity(number());
    else if (!strcmp(kind, "when")) when();
    else if (!strcmp(kind, "unplanned")) plans = 0;
    else return abilities_happen(kind);
    return true;
}

static bool obey(char *kind)
{
    if (abilities_answer(kind)) return true;
    if (!strcmp(kind, "casts")) {
        printf("%d\n", magic_user(who[number()], 0, 0, 0, SPEC_IDLE));
        return true;
    }
    if (!strcmp(kind, "feelings")) {
        feelings();
        return true;
    }
    if (!strcmp(kind, "trail")) {
        trail();
        return true;
    }
    if (!strcmp(kind, "next")) {
        next();
        return true;
    }
    if (!strcmp(kind, "humanoid")) {
        printf("%d\n", IsHumanoid(who[number()]));
        return true;
    }
    if (!strcmp(kind, "hunters")) {
        hunters();
        return true;
    }
    if (!strcmp(kind, "draw")) {
        printf("%d\n", number(0, 1023));
        return true;
    }
    if (!happens(kind)) return false;
    puts("done");
    return true;
}

int main(void)
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    PKILLABLE = 1;      /* as when the server starts */
    assign_spell_pointers();
    assign_max_race_attributes();
    land_forget = forget;
    return land_serve(obey);
}
