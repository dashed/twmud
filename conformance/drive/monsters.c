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
 *   hunts C D                 SetHunting
 *   seeks C ROOM TURNS        C follows a trail to this room, as programs have it
 *   turn C                    MobHunt
 *   humanoid C                IsHumanoid
 *   hunters                   where everybody is, and what trail they follow, a line for each; the
 *                             doors; who struck whom since the last time; what was read; and an empty
 *                             line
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
 * All others answer "done". */

#define main server_main
#include "main.c"
#undef main

#include "fight.h"
#include "opinion.h"
#include "spec.h"
#include "track.h"
#include "utility.h"
#include "land.h"
#include "listeners.h"

/* A fight is not what this is about: only that it begins. */
static struct { int who, whom; } struck[MOST];
static int strikes;

static void strike(struct char_data *ch, struct char_data *victim, int)
{
    struck[strikes].who = character(ch);
    struck[strikes++].whom = character(victim);
}

/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_mobact
#define special_affect_type special_affect_type_for_mobact
#define specialaffects specialaffects_for_mobact
#define attack_hit_type attack_hit_type_for_mobact
#define hit(ch, victim, type) strike(ch, victim, type)
#include "mobact.c"
#undef hit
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
    if (whom >= 0) set_fighting(ch, who[whom]);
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

static void hunters(void)
{
    for (int c = 0; c < characters; c++) {
        const struct char_data *ch = who[c];

        if (!ch) continue;
        printf("%d in %ld roams %d", c, (long)ch->in_room - first_room,
               !!IS_SET(ch->specials.mob_act, ACT_ROAM));
        if (ch->hunt_info) {
            printf(" hunts %d to %ld for %d by", character(ch->hunt_info->victim),
                   (long)ch->hunt_info->dest - first_room, ch->persist);
            print_steps(ch->hunt_info);
        }
        putchar('\n');
    }
    for (int r = 0; r < rooms; r++)
        for (int d = 0; d < 6; d++) {
            const struct room_direction_data *exit = room_db[first_room + r]->dir_option[d];

            if (exit) printf("door %d %d %d\n", r, d, exit->exit_info);
        }
    for (int s = 0; s < strikes; s++) printf("struck %d %d\n", struck[s].who, struck[s].whom);
    strikes = 0;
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

static void leaves(void)
{
    long c = number();
    struct char_data *ch = who[c];

    if (ch->desc) ch->desc->character = 0;
    ch->desc = 0;
    extract_char(ch);
    who[c] = 0;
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

SPECIAL(magic_user);

extern struct char_data *combat_list, *combat_next_dude;

static void forget(void)
{
    listeners_forget();
    path = 0;
    strikes = 0;
    combat_list = combat_next_dude = 0;
}

static bool obey(char *kind)
{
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
    if (!strcmp(kind, "shut")) shut();
    else if (!strcmp(kind, "moves")) moves();
    else if (!strcmp(kind, "peace")) PeacefulFlag = number();
    else if (!strcmp(kind, "fights")) fights();
    else if (!strcmp(kind, "hunts")) hunts();
    else if (!strcmp(kind, "seeks")) seeks();
    else if (!strcmp(kind, "turn")) MobHunt(who[number()]);
    else if (!strcmp(kind, "kinds")) kinds();
    else if (!strcmp(kind, "connect")) listeners_connect();
    else if (!strcmp(kind, "feels")) feels();
    else if (!strcmp(kind, "forgets")) forgets();
    else if (!strcmp(kind, "dislikes")) dislikes();
    else if (!strcmp(kind, "forgiven")) forgiven();
    else if (!strcmp(kind, "leaves")) leaves();
    else if (!strcmp(kind, "returns")) returns();
    else if (!strcmp(kind, "over")) free_the_gone();
    else return false;
    puts("done");
    return true;
}

int main(void)
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    land_forget = forget;
    return land_serve(obey);
}
