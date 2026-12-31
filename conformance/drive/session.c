/* The whole server in one program, one pulse at a time, for whoever wants to know what each
 * connection is in the middle of, and who controls which body. It is linked with the server's own
 * objects (compile::driver) and has the server's own world, commands and saves. It has nothing in
 * it that decides who gets in.
 *
 *   session          in the lib/ of a world of its own
 *
 * Its clients are on socket pairs, and time stands still but for `clock`. It reads a request from
 * each line. Bytes are in hexadecimal, and "-" is none. Each answer ends with an empty line.
 *
 *   texts                  the texts that the server has read at its start, each on a line:
 *                          motd, imotd, story
 *   greeting               read the next greeting without a connection
 *   making                 the tables of char_create.c: see making() below
 *   new SEED               disconnect everyone. Game::start_again clears their files afterwards.
 *                          Random numbers for line N of client C come from SEED, C and N
 *   door WHAT VALUE        who may come in: locked (WizLock), lawful, newcomers (AUTH_PLAYER),
 *                          players (player_count), or passwords, where 0 is the option -n
 *   ban SITE TYPE          a site is banned (ban.c)
 *   clock SECONDS          so much time passes
 *   connect ADDRESS        somebody new, who gets the next number, from 1 on, and is let in in the
 *                          next pulse. Answers with the greeting that they will be sent.
 *   see                    nothing happens
 *   reads CLIENT MOST      this client reads at most so many bytes before each answer from now on
 *   send CLIENT BYTES      from this client, also if the server has closed the connection
 *   hangup CLIENT          the client closes its end, also after the server has
 *   pulse                  a pulse of the game, and never one in which an hour begins
 *   hour                   the pulse in which an hour of the game begins
 *   run PULSES             so many pulses, one after the other, with all that is due in them; an
 *                          hour never begins
 *   do NAME LINE           this character does what the line says (typed_line), wherever
 *                          they are and whoever controls them
 *   kill NAME              they die (die in fight.c)
 *   strikes NAME           how they strike, in the body in which they act: TYPE_ in spells.h, and how
 *                          many effects of the skill `form` are upon them
 *   gone NAME              somebody takes them out of the world, as `purge` does (extract_char)
 *   shape NAME KIND        they take the shape of a new monster of this kind (spell_poly_self), as
 *                          cast_poly_self lets them once it has found one for their word
 *   tree NAME              they take the shape of a tree, as cast_tree lets them in the wilderness
 *   under NAME TYPE PLACE MORE
 *                          an effect of this spell is upon them for some hours, in the body in which they
 *                          act, and gives so much more at this place, APPLY_ in structs.h
 *   free NAME              nothing is upon them any more, in the body in which they act
 *   place NAME ROOM        they are in this room now
 *   fails NAME             they fail to break a door, in the body in which they act, and may learn
 *                          from it (LearnFromMistake)
 *   lessons NAME HOW MOST  they learn to break doors, by so many mistakes or uses, or as long as it
 *                          helps by practices or a master, who is a monster called teacher
 *   breaks NAME            how well they break doors now, with what they hold
 *   learns NAME SKILL HOW  this player or monster has learned the skill of this number so well
 *   learned NAME SKILL     how well they have, in the body in which they act
 *   rounds NAME FOE N      so many rounds of a fight in which the special procedure of that body acts,
 *                          and nothing else. Both are well and rested in each, the foe is armed, and no
 *                          blow is the end of it.
 *                          From then on others see it by its name: the procedures of some monsters
 *                          look for whom they fight by the first word that others see
 *
 *   charmed NAME MONSTER   a monster with a name has charmed them, as the spell does it
 *
 * And for spec/bodies.spock, in which a monster has a name, too:
 *
 *   comes NAME KIND ROOM   a new monster of this kind, whose only word is its name
 *   becomes NAME MONSTER   as `shape`, for one that is there
 *   ends NAME WAY          that very body, whoever is in it: extract (extract_char), die, kill
 *                          (raw_kill), trap (do_death_trap) or purge (purge_char)
 *   does NAME LINE         that very body does it, also if nobody is connected to it, as when a god
 *                          forces them
 *   empties NAME           nothing is left of what they carry, in the body in which they act
 *   bodies                 answers one line for each player and each monster with a name, and for any
 *                          other that has somebody in it, whose name is `?`:
 *                              is NAME PLAYER SHAPE CLIENT OWN INTO THINGS
 *                          1 or 0, whether it is a player's own body, and a shape; the client that
 *                          controls it or 0; the names of `orig` and of `curr`, or -; and the numbers
 *                          of the things that it has, with a comma after each
 *   mark NAME N            the unique team and home of a new body
 *   marked                 as bodies, with TEAM, HOME and ROOM just before THINGS
 *   give NAME ITEM         they carry one more of this kind of item
 *   inside NAME ITEM       one more of this kind is in what they were given last, as a zone puts it
 *                          there, whatever that is
 *   wane NAME              what they carry and what falls apart or fades with time does so when `run`
 *                          comes to the pulse of the hour in which it came
 *   set NAME WHAT VALUE    change something of them, or of a monster with a name: see set() below
 *   page NAME BYTES        they are shown this text, page by page (page_string)
 *   write NAME MOST        they write a text of at most so many bytes, as a note is written
 *   tear NAME              what they write on is gone
 *   written N              what this client has written, of the last text
 *   doorway NAME           whether they may edit and write on the north exit's description,
 *                          and its text and destination if the exit exists
 *   floor NAME             1 if they see a thing on the floor of their room, or 0
 *   saved NAME             what their save has: see saved() below
 *   spoil NAME             their save cannot be read any more
 *   copy NAME OTHER        the file of the other save has the first one in it now
 *   rehash NAME BYTES      this is in their save as what is kept of the password
 *   hash TYPED SALT        what the C library makes of a password
 *   help TOPIC             what do_help says of it (bytes): `text BYTES`
 *   authorize WHAT         a god does `authorize all` with yes, no or ask, and reads this
 *   monster NAME           1 if a kind of monster has this word in its name (isname), or 0
 *   room NUMBER            1 if there is a room with this number (real_roomp), or 0
 *   raze NUMBER            the room is gone (purge_one_room), as `purge room` does for gods
 *   kind NUMBER            how many monsters of this kind the zones count, and how many are there
 *   count ITEM             how many items of this kind the zones count
 *   disk WHAT PATH         from now on each operation on a file whose path has this in it `fails`, or
 *                          the first one `kills` the server, or, with -, neither: for a game that is
 *                          recorded (interpose/fileops.c)
 *   writes CLIENT          what this client has written so far, on whatever it is, or `nothing` if
 *                          they are not writing
 *                          that are no player's shape
 *   guild N                there is guild number 2 now, and Zorbane has brought it 10,001 gold, 10,002
 *                          and so on, N times
 *   opens N                there is guild number N now
 *   guilds                 the game has the guilds of guilds.dat: bootguilds(), which nothing calls
 *   chest N                the gold and the experience that guild N has
 *   stirs ROOM             1 if the river there flows, or whoever is there will be moved on, or 0
 *   enforest NAME          cast the spell directly, before the next pulse
 *   rebuild NUMBER         create the room again, while nobody is in it
 *   magic NAME             for each waiting spell its number and how many rooms it holds
 *   timers                 how many timers wait for a pulse, and how many for a time (events.c)
 *   items                  what does not fit together about the items in the game, see items() below
 *   bounds                 each field of @set, with the least and the most that goes there
 *   fields NAME            what each of them is now, in the body in which they act: see fields() below
 *   fields NAME newest     as above, for the first of that name in the same room
 *   owners NAME            owners of the prototype name, then of this monster's name, short
 *                          and long descriptions, and description
 *   kinds                  the same for one monster of each kind, each after a line `kind NUMBER`
 *   casino COINS           the bank of the casino has so many more
 *
 * `connect` to `tear` have the answer
 *
 *   client N STATE BYTES   for each client that was connected before: what the connection is in the
 *                          middle of (CON_ in structs.h), or `closed`; and what was received
 *   body NAME ROOM FROM HOME LEVEL TRUST N FLAGS TITLE
 *                          for each player's character in the world: the room, the one that it was
 *                          pulled from into the void or -1, its home, the highest of its levels,
 *                          how far it is trusted, the client that controls it or 0, PLR_ in
 *                          structs.h, and its title. For one in another shape, the rooms, the
 *                          client and the flags are those of the shape.
 */

#include <arpa/inet.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

#include <map>
#include <new>
#include <string>

struct descriptor_data;
static void noted_nanny(struct descriptor_data *d, const char *line);

#define nanny noted_nanny
#define whod_loop no_whod
#define gmcp_boot boot_once
#define main server_main
#include "main.c"
#undef main
#undef gmcp_boot
#undef nanny

#include "array.h"
#include "trackchar.h"
#include "handler.h"
#include "recept.h"
#include "modify.h"
#include "act.h"
#include "find.h"
#include "multiclass.h"
#include "guilds.h"
#include "util_str.h"
#include "char_create.h"
#include "race.h"
#include "spells.h"
#include "magicutils.h"
#include "spell_procs.h"
#include "trap.h"
#include "spec.h"
#include "varfunc.h"
#include "team.h"

#ifndef __THROW
#define __THROW
#endif

extern volatile sig_atomic_t shutdown_signal;
extern int goaway, slownames, pulse, AUTH_PLAYER, no_passwords, connected, WizLock;
extern char motd[], imotd[], story[], greeting[];
extern struct ban_list_element *ban_list;
extern const char *RaceName[];
void nanny(struct descriptor_data *d, const char *line);
void gmcp_boot(void);
void load_next_greet(void);
struct obj_data *die(struct char_data *ch);
void purge_one_room(room_num rnum, struct room_data *rp, room_num *range);
int isbanned(char *host);
extern struct Guild guilds[];
void bootguilds();
bool glog(char *name, int type, int amount, int gnum);

enum { MOST_CLIENTS = 128 };

/* The clients, from 1 on: their ends of the connections, and the server's. */
static struct {
    int fd, served, lines, gone;
    size_t reads;   /* so many bytes at most before each answer */
    struct in_addr address;
    /* That the server has accepted them, and what they have sent before that. */
    int accepted;
} clients[MOST_CLIENTS + 1];
static int last;
static FILE *answers;

/* ---- What the server would otherwise take from the machine ---- */

enum { START = 1000000000 };
static time_t now = START;

time_t time(time_t *out) __THROW
{
    if (out)
        *out = now;
    return now;
}

/* The numbers that are drawn while somebody who is not playing is answered, and all others. */
static unsigned long long seed, asked, others = 1;
static int asking;

long random(void) __THROW
{
    unsigned long long *state = asking ? &asked : &others;

    *state = *state * 6364136223846793005ULL + 1442695040888963407ULL;
    return (long)(*state >> 33);
}

/* The client that waits for the server to accept it, or 0. */
static int waiting(void)
{
    int i;

    for (i = 1; i <= last; i++)
        if (!clients[i].accepted)
            return i;
    return 0;
}

int accept(int s, struct sockaddr *address, socklen_t *size)
{
    int i = waiting();

    memset(address, 0, *size);
    clients[i].accepted = 1;
    return clients[i].served;
}

int getpeername(int fd, struct sockaddr *address, socklen_t *size) __THROW
{
    struct sockaddr_in *in = (struct sockaddr_in *)address;
    int i;

    /* The newest first: one that is gone may have had the same number. */
    for (i = last; i > 0; i--)
        if (clients[i].served == fd) {
            memset(in, 0, *size);
            in->sin_family = AF_INET;
            in->sin_addr = clients[i].address;
            return 0;
        }
    return -1;
}

/* game_loop looks at its connections with one select, and sleeps in another, which has none. It
 * goes on for one pulse. */
int select(int n, fd_set *input, fd_set *output, fd_set *gone, struct timeval *wait)
{
    int fd;

    if (!input) {
        goaway = 1;
        return 0;
    }
    for (fd = 0; fd < n; fd++)
        if (FD_ISSET(fd, input)) {
            struct pollfd look = {fd, POLLIN, 0};

            if (!(fd == 0 ? waiting() : poll(&look, 1, 0) > 0))
                FD_CLR(fd, input);
        }
    /* Whoever does not read has a connection that is full. All of them are asked, also those that
     * are above n, which is not right after a second start. */
    for (fd = 0; fd < FD_SETSIZE; fd++)
        if (FD_ISSET(fd, output)) {
            struct pollfd room = {fd, POLLOUT, 0};

            if (poll(&room, 1, 0) <= 0)
                FD_CLR(fd, output);
        }
    FD_ZERO(gone);
    return 1;
}

void no_whod(void)
{
}

void boot_once(void)
{
    static int booted;

    if (!booted++)
        gmcp_boot();
}

/* ---- Who is who ---- */

static int client_of(struct descriptor_data *d)
{
    int i;

    for (i = last; d && i > 0; i--)
        if (!clients[i].gone && clients[i].accepted && clients[i].served == d->descriptor)
            return i;
    return 0;
}

static struct descriptor_data *serving(int client)
{
    struct descriptor_data *d, *found = 0;

    EACH_DESCRIPTOR(iter, d)
        if (client_of(d) == client)
            found = d;
    END_ITER(iter);
    return found;
}

static void noted_nanny(struct descriptor_data *d, const char *line)
{
    int client = client_of(d);

    asked = seed + client * 1000003ULL + clients[client].lines++ * 7919ULL;
    asking = 1;
    nanny(d, line);
    asking = 0;
}

static struct char_data *player(const char *name)
{
    struct char_data *ch, *found = 0;

    EACH_CHARACTER(iter, ch)
        if (IS_PC(ch) && !ch->orig && !str_cmp(GET_REAL_NAME(ch), name))
            found = ch;
    END_AITER(iter);
    return found;
}

/* ---- Requests ---- */

static char bytes[1 << 16];

static char *unhex(const char *hex)
{
    size_t n = 0;
    unsigned byte;

    if (strcmp(hex, "-"))
        for (; hex[0] && hex[1] && n < sizeof(bytes) - 1; hex += 2) {
            sscanf(hex, "%2x", &byte);
            bytes[n++] = (char)byte;
        }
    bytes[n] = 0;
    return bytes;
}

static void put_hex(const char *from, size_t n)
{
    size_t i;

    if (!n)
        fputc('-', answers);
    for (i = 0; i < n; i++)
        fprintf(answers, "%02x", (unsigned char)from[i]);
}

static void put_text(const char *what, const char *text)
{
    fprintf(answers, "%s ", what);
    put_hex(text ? text : "", text ? strlen(text) : 0);
    fputc('\n', answers);
}

static void report(void)
{
    struct char_data *ch, *shape;
    int i;

    for (i = 1; i <= last; i++) {
        char got[1 << 16];
        size_t most = MIN(sizeof(got), clients[i].reads);
        struct descriptor_data *d;
        size_t n = 0;
        ssize_t more = -1;

        if (clients[i].gone || !clients[i].accepted)
            continue;
        while (clients[i].fd >= 0 && n < most
               && (more = recv(clients[i].fd, got + n, most - n, MSG_DONTWAIT)) > 0)
            n += more;
        d = serving(i);
        if (d)
            fprintf(answers, "client %d %d ", i, d->connected);
        else {
            fprintf(answers, "client %d closed ", i);
            clients[i].gone = 1; /* the client keeps its end until `hangup` */
        }
        put_hex(got, n);
        fputc('\n', answers);
    }
    EACH_CHARACTER(iter, ch)
        if (IS_PC(ch) && !ch->orig) {
            shape = curr_character(ch);
            fprintf(answers, "body %s %ld %ld %d %d %d %d %lu ", GET_REAL_NAME(ch),
                    (long)shape->in_room, (long)shape->specials.was_in_room, (int)GET_HOME(ch),
                    GetMaxLevel(ch), ch->player.trust, client_of(shape->desc),
                    shape->specials.flags);
            put_hex(ch->player.title ? ss_data(ch->player.title) : "",
                    ch->player.title ? strlen(ss_data(ch->player.title)) : 0);
            fputc('\n', answers);
        }
    END_AITER(iter);
}

static void beat(void)
{
    goaway = 0;
    game_loop(0);
}

/* The monsters of spec/bodies.spock. One that is gone stays in it until its name comes again. */
static std::map<std::string, struct char_data *> monsters;

static bool is_there(struct char_data *who)
{
    struct char_data *ch;
    bool found = false;

    EACH_CHARACTER(iter, ch)
        found |= ch == who;
    END_AITER(iter);
    return found;
}

static struct char_data *monster(const char *name)
{
    struct char_data *who = monsters.count(name) ? monsters[name] : 0;

    return is_there(who) ? who : 0;
}

static void monster_comes(const char *name, int kind, int room)
{
    struct char_data *who = make_mobile(kind, VIRTUAL);
    std::map<std::string, struct char_data *>::iterator i = monsters.begin();

    /* Where one was that is gone. */
    while (i != monsters.end())
        if (i->second == who)
            monsters.erase(i++);
        else
            ++i;
    monsters[name] = who;
    ss_free(who->player.name);
    who->player.name = ss_make(name);
    char_to_room(who, room);
}

static const char *name_of(struct char_data *who)
{
    std::map<std::string, struct char_data *>::iterator i;

    if (!who)
        return "-";
    if (!IS_NPC(who))
        return GET_REAL_NAME(who);
    for (i = monsters.begin(); i != monsters.end(); ++i)
        if (i->second == who)
            return i->first.c_str();
    return "?";
}

static void bodies(bool marked)
{
    struct char_data *ch;
    struct obj_data *obj;

    EACH_CHARACTER(iter, ch) {
        if (*name_of(ch) == '?' && !IS_PC(ch) && !ch->orig && !ch->curr && !ch->desc)
            continue;
        fprintf(answers, "is %s %d %d %d %s %s ", name_of(ch), !IS_NPC(ch), IS_NPC(ch) && IS_PC(ch),
                client_of(ch->desc), name_of(ch->orig), name_of(ch->curr));
        if (marked) {
            char name[] = "ctf_team";
            Variable *team = get_mob_var(ch, name);
            fprintf(answers, "%ld %d %ld ", team ? team->Value() : 0L, GET_HOME(ch),
                    (long)ch->in_room);
        }
        for (obj = ch->carrying; obj; obj = obj->next_content)
            fprintf(answers, "%d,", obj_index[obj->item_number].virt);
        fputc('\n', answers);
    }
    END_AITER(iter);
}

/* That very body, by the name of a monster or of a player. */
static struct char_data *body(const char *name)
{
    struct char_data *who = monster(name) ? monster(name) : player(name);

    if (!who) {
        fprintf(stderr, "nobody is called %s\n", name);
        exit(1);
    }
    return who;
}

static void is_well(struct char_data *ch)
{
    GET_HIT(ch) = GET_MAX_HIT(ch);
    GET_MANA(ch) = 100;
    GET_MOVE(ch) = 100;
    GET_POS(ch) = POSITION_FIGHTING;
}

static void rounds(struct char_data *ch, struct char_data *foe, int rounds)
{
    ss_free(foe->player.short_descr);
    foe->player.short_descr = ss_share(foe->player.name);
    for (; rounds > 0; rounds--) {
        is_well(ch);
        is_well(foe);
        GET_HIT(foe) = 30000;
        if (!foe->equipment[WIELD])
            equip_char(foe, make_object(3022, VIRTUAL | NORAND), WIELD);
        if (!ch->specials.fighting)
            set_fighting(ch, foe);
        mob_index[ch->nr].func(ch, 0, 0, "", SPEC_FIGHT);
    }
    stop_fighting(ch);
    if (foe->specials.fighting)
        stop_fighting(foe);
}

void PracSpell(struct char_data *ch, int max, int clss, char *arg);
SPECIAL(ninja_master);

/* A warrior learns to break doors, one lesson after the other: from mistakes, from what goes well, or
 * from a teacher of warriors or a ninja master, until these two teach no more. */
static void lessons(struct char_data *ch, const char *how, int lessons, struct char_data *teacher)
{
    char skill[] = "doorbash";
    int had = -1;

    ch->player.clss |= CLASS_WARRIOR;
    if (!teacher->skills)
        SpaceForSkills(teacher);
    for (; lessons > 0; lessons--) {
        if (!strcmp(how, "mistakes"))
            LearnFromMistake(ch, SKILL_DOORBASH, 1, 90);
        else if (!strcmp(how, "uses"))
            skill_learn(ch, SKILL_DOORBASH);
        else if (had == has_learned(ch, SKILL_DOORBASH))
            return;
        else {
            had = has_learned(ch, SKILL_DOORBASH);
            ch->specials.spells_to_learn = 1;
            GET_GOLD(ch) = 1000000;
            if (!strcmp(how, "practices"))
                PracSpell(ch, 50, WARRIOR_LEVEL_IND, skill);
            else
                ninja_master(teacher, ch, 164, skill, SPEC_CMD);
        }
    }
}

static void ends(struct char_data *who, const char *way)
{
    if (!strcmp(way, "die"))
        die(who);
    else if (!strcmp(way, "kill"))
        raw_kill(who);
    else if (!strcmp(way, "trap"))
        do_death_trap(who);
    else if (!strcmp(way, "purge"))
        purge_char(who);
    else
        extract_char(who);
}

static void start_again(void)
{
    std::map<std::string, struct char_data *>::iterator m;
    struct descriptor_data *d;
    struct char_data *ch;
    int i;

    EACH_DESCRIPTOR(iter, d)
        close_socket(d, FALSE);
    END_ITER(iter);
    EACH_CHARACTER(iter, ch)
        if (IS_PC(ch) && !ch->orig)
            extract_char(ch);
    END_AITER(iter);
    for (m = monsters.begin(); m != monsters.end(); ++m)
        if (is_there(m->second))
            extract_char(m->second);
    monsters.clear();
    for (i = 1; i <= last; i++) {
        if (clients[i].fd >= 0)
            close(clients[i].fd);
        if (!clients[i].accepted)
            close(clients[i].served);
    }
    memset(clients, 0, sizeof(clients));
    last = 0;
    while (ban_list) {
        struct ban_list_element *first = ban_list;

        ban_list = first->next;
        FREE(first);
    }
    WizLock = lawful = AUTH_PLAYER = no_passwords = 0;
    player_count = 1;
    now = START;
    TrackingSystem.~CharTracker();
    new (&TrackingSystem) CharTracker;
}

/* What @set writes, by its names. */
static void fields(struct char_data *ch)
{
    int level = GET_LEVEL(ch, 0), i;

    /* -1 if not the same in all classes */
    for (i = 1; i <= MAX_LEVEL_IND; i++)
        if (GET_LEVEL(ch, i) != level)
            level = -1;
#define FIELD(name, value) fprintf(answers, "%s %ld\n", name, (long)(value))
    FIELD("chaos", CHAOS);
    FIELD("pkill", PKILLABLE);
    FIELD("fountlev", FOUNTAIN_LEVEL);
    FIELD("fountgold", FOUNTAIN_GOLD);
    FIELD("group", GROUP_RES);
    FIELD("areafx", AREA_FX_DEADLY);
    FIELD("disaster", DISASTER);
    FIELD("pirate", PIRATEQST);
    FIELD("casino", CASINO_BANK);
    FIELD("seeinvis", ch->specials.see_invis_level);
    FIELD("glevel", ch->guild_level);
    FIELD("guild", ch->in_guild);
    FIELD("gnumber", ch->player.guildinfo.guildnumber);
    FIELD("gflags", ch->player.guildinfo.guildflags);
    FIELD("timer", ch->specials.timer);
    FIELD("alignment", GET_ALIGNMENT(ch));
    FIELD("class", ch->player.clss);
    FIELD("experience", GET_EXP(ch));
    FIELD("level", level);
    FIELD("sex", GET_SEX(ch));
    FIELD("hitpts", GET_HIT(ch));
    FIELD("mhitpts", ch->points.max_hit);
    FIELD("tohit", GET_HITROLL(ch));
    FIELD("todam", GET_DAMROLL(ch));
    FIELD("armorclass", GET_AC(ch));
    FIELD("bank", GET_BANK(ch));
    FIELD("gold", GET_GOLD(ch));
    FIELD("practice", ch->specials.spells_to_learn);
    FIELD("age", (now - ch->player.time.birth) / SECS_PER_MUD_YEAR);
    FIELD("str", ch->abilities.str);
    FIELD("stradd", ch->abilities.str_add);
    FIELD("int", ch->abilities.intel);
    FIELD("wis", ch->abilities.wis);
    FIELD("dex", ch->abilities.dex);
    FIELD("con", ch->abilities.con);
    FIELD("chr", ch->abilities.cha);
    FIELD("peaceful", PeacefulFlag);
    FIELD("mana", ch->points.mana);
    FIELD("maxmana", ch->points.max_mana);
    FIELD("move", ch->points.move);
    FIELD("maxmove", ch->points.max_move);
    FIELD("bhdice", ch->specials.damnodice);
    FIELD("bhsize", ch->specials.damsizedice);
    FIELD("thirst", ch->specials.conditions[THIRST]);
    FIELD("hunger", ch->specials.conditions[FULL]);
    FIELD("drunk", ch->specials.conditions[DRUNK]);
    FIELD("trust", ch->player.trust);
    FIELD("home", GET_HOME(ch));
    FIELD("mpstate", ch->player.mpstate);
#undef FIELD
}

/* One of each kind comes, and goes again. */
static void each_kind(void)
{
    struct char_data *one;
    int kind;

    for (kind = 0; kind <= top_of_mobt; kind++) {
        one = read_mobile(kind);
        char_to_room(one, 0);
        fprintf(answers, "kind %d\n", mob_index[kind].virt);
        fields(one);
        extract_char(one);
    }
}

static int set(const char *name, const char *what, long value)
{
    struct char_data *ch = player(name);

    if (!ch)
        ch = monster(name);
    if (!ch)
        return 0;
    if (!strcmp(what, "level")) {
        GET_LEVEL(ch, WARRIOR_LEVEL_IND) = value;
        UpdateMaxLevel(ch);
    } else if (!strcmp(what, "trust")) {
        ch->player.trust = value;
        ch->player.godinfo.cmdset = value ? ~0 : 0;
    } else if (!strcmp(what, "gold"))
        GET_GOLD(ch) = value;
    else if (!strcmp(what, "bank"))
        GET_BANK(ch) = value;
    else if (!strcmp(what, "murdered"))    /* another player has killed them, or lightning will */
        ch->player.pkillinfo.status = value;
    else if (!strcmp(what, "home"))
        GET_HOME(ch) = value;
    else if (!strcmp(what, "flags"))    /* PLR_ in structs.h */
        ch->specials.flags = value;
    else if (!strcmp(what, "hit")) {
        GET_HIT(ch) = value;
        update_pos(ch);
    }
    else if (!strcmp(what, "mana"))
        GET_MANA(ch) = value;
    else if (!strcmp(what, "assistant"))    /* of the master of this guild */
        ch->player.guildinfo.makeassistant(value);
    else if (!strcmp(what, "protected"))
        ch->delete_flag = value ? PROTECT : 0;
    else if (!strcmp(what, "melt")) {   /* how well, as a shapeshifter of the first level */
        GET_LEVEL(ch, SHIFTER_LEVEL_IND) = 1;
        learns(ch, SKILL_MELT, value);
    }
    else if (!strcmp(what, "shifting")) {   /* the same of the twentieth level, to shift and to cocoon */
        GET_LEVEL(ch, SHIFTER_LEVEL_IND) = 20;
        learns(ch, SKILL_SHIFT, value);
        learns(ch, SKILL_REGEN, value);
    }
    else if (!strcmp(what, "forming")) {   /* how well, as a shifter of the twentieth level */
        GET_LEVEL(ch, SHIFTER_LEVEL_IND) = 20;
        learns(ch, SKILL_FORM, value);
    }
    else if (!strcmp(what, "sampling")) {  /* as a shifter of this level, who has learned it all */
        GET_LEVEL(ch, SHIFTER_LEVEL_IND) = value;
        UpdateMaxLevel(ch);
        learns(ch, SKILL_SAMPLE, 100);
    }
    else if (!strcmp(what, "scrying")) {   /* as a psionist of this level, who never fails */
        GET_LEVEL(ch, PSI_LEVEL_IND) = value;
        UpdateMaxLevel(ch);
        learns(ch, SKILL_SCRY, 101);
    }
    else if (!strcmp(what, "aura")) {      /* as a paladin of this level, who has learned it all */
        GET_LEVEL(ch, PALADIN_LEVEL_IND) = value;
        UpdateMaxLevel(ch);
        learns(ch, SKILL_AURA, 100);
    }
    else if (!strcmp(what, "healing")) {   /* as a cleric of this level, who never fails */
        GET_LEVEL(ch, CLERIC_LEVEL_IND) = value;
        ch->player.clss |= CLASS_CLERIC;
        UpdateMaxLevel(ch);
        learns(ch, SPELL_CURE_LIGHT, 101);
    }
    else if (!strcmp(what, "ride"))
        learns(ch, SKILL_RIDE, value);
    else if (!strcmp(what, "doorbash"))
        learns(curr_character(ch), SKILL_DOORBASH, value);
    else if (!strcmp(what, "hide")) {   /* how well, as a thief of the twentieth level */
        GET_LEVEL(ch, THIEF_LEVEL_IND) = 20;
        learns(ch, SKILL_HIDE, value);
    }
    else if (!strcmp(what, "ram")) {    /* what they hold makes them so much better at breaking doors; 0
                                           is nothing. What they held before is gone */
        struct char_data *acts = curr_character(ch);

        if (acts->equipment[HOLD])
            extract_obj(unequip_char(acts, HOLD));
        if (value) {
            struct obj_data *ram = make_object(3022, VIRTUAL | NORAND);

            ram->affected[0].location = APPLY_DOORBASH;
            ram->affected[0].modifier = value;
            equip_char(acts, ram, HOLD);
        }
    }
    else if (!strcmp(what, "stabbing"))
        learns(ch, SKILL_BACKSTAB, value);
    else if (!strcmp(what, "exploding"))
        learns(ch, SKILL_EXPLODE, value);
    else if (!strcmp(what, "exp"))
        GET_EXP(ch) = value;
    else if (!strcmp(what, "thirst"))
        curr_character(ch)->specials.conditions[THIRST] = value;
    else if (!strcmp(what, "hunger"))
        curr_character(ch)->specials.conditions[FULL] = value;
    else if (!strcmp(what, "drunk"))
        curr_character(ch)->specials.conditions[DRUNK] = value;
    else
        return 0;
    return 1;
}

/* What a save has, read by the server itself: one line for each part, or none if there is no save
 * that can be read. */
static void saved(const char *name)
{
    struct char_data *ch = LoadChar(0, name, READ_ALL);

    if (!ch)
        return;
    fprintf(answers, "name %s\n", GET_REAL_NAME(ch));
    fprintf(answers, "hash %s\n", ch->pwd ? ch->pwd : "");
    fprintf(answers, "is %d %d %d %d\n", GET_SEX(ch), GET_RACE(ch), GET_CLASS(ch),
            ch->specials.alignment);
    fprintf(answers, "has %d %d %d %d %d %d %d\n", ch->abilities.str, ch->abilities.str_add,
            ch->abilities.intel, ch->abilities.wis, ch->abilities.dex, ch->abilities.con,
            ch->abilities.cha);
    fprintf(answers, "size %d %d\n", ch->player.weight, ch->player.height);
    fprintf(answers, "born %ld\n", (long)ch->player.time.birth);
    fprintf(answers, "gold %d\n", GET_GOLD(ch));
    fprintf(answers, "bank %d\n", GET_BANK(ch));
    fprintf(answers, "where %ld %ld\n", (long)ch->in_room, (long)GET_HOME(ch));
    fprintf(answers, "may %d %lu %d\n", ch->player.trust, ch->specials.flags, ch->invis_level);
    fprintf(answers, "level %d\n", GetMaxLevel(ch));
    fprintf(answers, "protected %d\n", !!IS_SET(ch->delete_flag, PROTECT));
    /* Since when they are away, and whether time can heal anything. */
    fprintf(answers, "rests %ld %d\n", (long)ch->player.time.logon,
            GET_MANA(ch) != mana_limit(ch) || GET_HIT(ch) != hit_limit(ch) ||
                GET_MOVE(ch) != move_limit(ch));
    if (ch->player.title)
        put_text("title", ss_data(ch->player.title));
    if (ch->player.description)
        put_text("description", ss_data(ch->player.description));
    put_text("host", ch->specials.hostname);
    count_objects = FALSE;
    free_char(ch);
    count_objects = TRUE;
}

/* For each race that a player can be, in the order of the choices: its number and name; what the
 * six rolls must be at least and at most, and what is added to them, in the order str, int, wis,
 * dex, con, cha; the alignments, a bit for each choice; and three numbers each for the weight and
 * the height of a man, those of a woman, and the age. After it, the classes that it can have. Then
 * for each class the least of the six, and the alignments. */
static void making(void)
{
    const struct allowed_class *c;
    int i;

    for (i = 0; i < MAX_PLAYER_RACE; i++) {
        const struct player_race_stats *r = plyr_race_stats + i;
        const struct player_race_mods *m = plyr_race_mods + i;
        const struct descript *d = Race_Characteristic;
        const struct base_with_mod *size[5];
        int j, race = playerraces[i], align = 0;

        for (j = 0; j < MAX_PLAYER_RACE; j++)
            if (Race_Align[j].race == race)
                align = Race_Align[j].align;
        while (d->Race != race)
            d++;
        size[0] = &d->Male_Weight;
        size[1] = &d->Male_Height;
        size[2] = &d->Female_Weight;
        size[3] = &d->Female_Height;
        size[4] = &d->Age;
        fprintf(answers, "race %d ", race);
        put_hex(RaceName[race], strlen(RaceName[race]));
        fprintf(answers, " %d %d %d %d %d %d %d %d %d %d %d %d", r->min_str, r->max_str,
                r->min_int, r->max_int, r->min_wis, r->max_wis, r->min_dex, r->max_dex,
                r->min_con, r->max_con, r->min_cha, r->max_cha);
        fprintf(answers, " %d %d %d %d %d %d %d", m->str_mod, m->int_mod, m->wis_mod,
                m->dex_mod, m->con_mod, m->cha_mod, align);
        for (j = 0; j < 5; j++)
            fprintf(answers, " %d %d %d", size[j]->base, size[j]->min_mod, size[j]->max_mod);
        fputc('\n', answers);
        for (j = 0; Classes_allowed_by_Race[j].race != race; j++)
            ;
        for (c = Classes_allowed_by_Race[j].Classes; c->class_name; c++) {
            fprintf(answers, "may-be %d ", c->class_type);
            put_hex(c->class_name, strlen(c->class_name));
            fputc('\n', answers);
        }
    }
    for (i = 0; i <= MAX_LEVEL_IND; i++) {
        const struct class_requirement *r = plyr_class_requirements + i;
        int j, align = 0;

        for (j = 0; j <= MAX_LEVEL_IND; j++)
            if (Class_Align[j].class_type == 1 << i)
                align = Class_Align[j].align;
        fprintf(answers, "class %d %d %d %d %d %d %d %d\n", 1 << i, r->str_req, r->int_req,
                r->wis_req, r->dex_req, r->con_req, r->cha_req, align);
    }
}

/* How often each item is somewhere: in a room, on somebody, or in one of these; and how many there
 * are of each kind. */
static std::map<struct obj_data *, int> somewhere;
static std::map<int, int> kinds;

static void there_is(struct obj_data *obj)
{
    for (; obj; obj = obj->next_content) {
        somewhere[obj]++;
        if (obj->item_number >= 0) kinds[obj->item_number]++;
        there_is(obj->contains);
    }
}

/* Each item in the game is in the list of all items once, and of each kind there are as many as the
 * server counts, which has those in the saves of who is away, too. What is not so is told:
 *
 *   listed N NAME          it is somewhere, and so many times in the list
 *   nowhere NAME           it is in the list, and nowhere
 *   counted N of M NUMBER  the server counts N of a kind, and M are somewhere
 *   holds N of M NAME      the server takes what is in it to weigh N, and that weighs M
 *   monster N NAME         it is no corpse, and has the monster N of one: what is behind its effects */
static void items(void)
{
    std::map<struct obj_data *, int> listed;
    struct char_data *ch;
    struct obj_data *obj;

    somewhere.clear();
    kinds.clear();
    for (int i = 0; i < WORLD_SIZE; i++)
        if (real_roomp(i)) there_is(real_roomp(i)->contents);
    EACH_CHARACTER(iter, ch) {
        there_is(ch->carrying);
        for (int i = 0; i < MAX_WEAR; i++) there_is(ch->equipment[i]);
    }
    END_AITER(iter);
    EACH_OBJECT(iter, obj) {
        listed[obj]++;
    }
    END_AITER(iter);

    std::map<struct obj_data *, int>::iterator i;
    for (i = somewhere.begin(); i != somewhere.end(); ++i)
        if (listed[i->first] != 1)
            fprintf(answers, "listed %d %s\n", listed[i->first], OBJ_NAME(i->first));
    for (i = listed.begin(); i != listed.end(); ++i)
        if (i->second && !somewhere.count(i->first))
            fprintf(answers, "nowhere %s\n", OBJ_NAME(i->first));
    for (i = listed.begin(); i != listed.end(); ++i)
        if (i->second && i->first->char_vnum && !IS_CORPSE(i->first))
            fprintf(answers, "monster %d %s\n", i->first->char_vnum, OBJ_NAME(i->first));
    for (i = somewhere.begin(); i != somewhere.end(); ++i) {
        int weigh = 0;
        for (obj = i->first->contains; obj; obj = obj->next_content) weigh += GET_OBJ_WEIGHT(obj);
        if (i->first->obj_flags.cont_weight != weigh)
            fprintf(answers, "holds %d of %d %s\n", i->first->obj_flags.cont_weight, weigh,
                    OBJ_NAME(i->first));
    }
    for (int kind = 0; kind <= top_of_objt; kind++)
        if (obj_index[kind].number != kinds[kind])
            fprintf(answers, "counted %ld of %d %d\n", (long)obj_index[kind].number, kinds[kind],
                    obj_index[kind].virt);
}

static char *written[MOST_CLIENTS + 1]; /* by each client */

/* A god does this who is nowhere, sees no colors and reads all at once. Answers `text BYTES`. */
static void a_god_types(void (*command)(struct char_data *, char *, int), const char *line)
{
    static struct descriptor_data reads;
    static struct char_data *who;
    char text[MAX_STRING_LENGTH * 2] = "", typed[MAX_INPUT_LENGTH];

    if (!who) {
        CREATE(who, struct char_data, 1);
        clear_char(who);
        who->player.name = ss_make("Nobody");
        who->player.trust = TRUST_GOD;
        who->specials.flags = PLR_CONTINUOUS;
        who->desc = &reads;
        reads.character = who;
    }
    strcpy(typed, line);
    command(who, typed, 0);
    while (get_from_q(&reads.output, text + strlen(text), sizeof(text) - strlen(text)))
        ;
    put_text("text", text);
}

static void answer(char *request)
{
    char *word[6];
    struct char_data *ch = 0;
    int n = 0;

    for (word[0] = strtok(request, " "); word[n] && n < 5; word[n] = strtok(0, " "))
        n++;
    if (!word[0])
        return;
#define IS(name, count) (!strcmp(word[0], name) && n == count + 1)
    if (IS("texts", 0)) {
        put_text("motd", motd);
        put_text("imotd", imotd);
        put_text("story", story);
        return;
    } else if (IS("greeting", 0)) {
        load_next_greet();
        put_text("greeting", greeting);
        return;
    } else if (IS("making", 0)) {
        making();
        return;
    } else if (IS("new", 1)) {
        start_again();
        seed = strtoull(word[1], 0, 10);
        return;
    } else if (IS("door", 2)) {
        int value = atoi(word[2]);

        if (!strcmp(word[1], "locked"))
            WizLock = value;
        else if (!strcmp(word[1], "lawful"))
            lawful = value;
        else if (!strcmp(word[1], "newcomers"))
            AUTH_PLAYER = value;
        else if (!strcmp(word[1], "players"))
            player_count = value;
        else if (!strcmp(word[1], "passwords"))
            no_passwords = !value;
        return;
    } else if (IS("ban", 2)) {
        struct ban_list_element *more;

        CREATE(more, struct ban_list_element, 1);
        strcpy(more->site, word[1]);
        more->type = atoi(word[2]);
        more->next = ban_list;
        ban_list = more;
        return;
    } else if (IS("clock", 1)) {
        now += atol(word[1]);
        return;
    } else if (IS("connect", 1)) {
        int ends[2];

        if (last == MOST_CLIENTS || socketpair(AF_UNIX, SOCK_STREAM, 0, ends)) {
            perror("connect");
            exit(3);
        }
#ifdef __APPLE__
        /* macOS defaults Unix stream buffers to 8 KiB, far below Linux's 208 KiB;
         * match Linux so single-pulse lists and backpressure thresholds align. */
        {
            int buf = 212992;
            setsockopt(ends[0], SOL_SOCKET, SO_SNDBUF, &buf, sizeof(buf));
            setsockopt(ends[0], SOL_SOCKET, SO_RCVBUF, &buf, sizeof(buf));
            setsockopt(ends[1], SOL_SOCKET, SO_SNDBUF, &buf, sizeof(buf));
            setsockopt(ends[1], SOL_SOCKET, SO_RCVBUF, &buf, sizeof(buf));
        }
#endif
        last++;
        clients[last].fd = ends[0];
        clients[last].served = ends[1];
        clients[last].lines = clients[last].gone = clients[last].accepted = 0;
        clients[last].reads = 1 << 16;
        inet_aton(word[1], &clients[last].address);
        /* The server reads it again for whoever comes. */
        load_next_greet();
        put_text("greeting", greeting);
        return;
    } else if (IS("hash", 2)) {
        char typed[64];

        strcpy(typed, unhex(word[1]));
        fprintf(answers, "%s\n", crypt(typed, unhex(word[2])));
        return;
    } else if (IS("help", 1)) {
        a_god_types(do_help, unhex(word[1]));
        return;
    } else if (IS("authorize", 1)) {
        char all[MAX_INPUT_LENGTH];

        sprintf(all, "all %s", word[1]);
        a_god_types(do_auth, all);
        return;
    } else if (IS("monster", 1)) {
        int i, found = 0;

        for (i = 0; i <= top_of_mobt; i++)
            found |= isname(word[1], mob_index[i].name);
        fprintf(answers, "%d\n", !!found);
        return;
    } else if (IS("items", 0)) {
        items();
        return;
    } else if (IS("fields", 1) || (IS("fields", 2) && !strcmp(word[2], "newest"))) {
        struct char_data *who = curr_character(body(word[1]));
        if (n == 3)
            who = real_roomp(who->in_room) ? get_char_room(word[1], who->in_room) : NULL;
        if (who)
            fields(who);
        return;
    } else if (IS("owners", 1)) {
        struct char_data *mob = body(word[1]);
        if (!IS_NPC(mob) || mob->nr < 0 || mob->nr > top_of_mobt || !mob_index[mob->nr].proto)
            return;
        const struct char_data *kind = (struct char_data *)mob_index[mob->nr].proto;
        sstring_t *texts[] = {kind->player.name, mob->player.name, mob->player.short_descr,
                              mob->player.long_descr, mob->player.description};
        for (size_t i = 0; i < sizeof(texts) / sizeof(*texts); i++)
            fprintf(answers, "%u\n", texts[i] ? (unsigned)texts[i]->ref_count : 0U);
        return;
    } else if (IS("kinds", 0)) {
        each_kind();
        return;
    } else if (IS("casino", 1)) {
        casino_gets(atoi(word[1]));
    } else if (IS("bounds", 0)) {
        const struct set_bound *bound;

        for (bound = set_bounds; bound->field; bound++)
            fprintf(answers, "%s %d %d\n", bound->field, bound->least, bound->most);
        return;
    } else if (IS("comes", 3)) {
        monster_comes(word[1], atoi(word[2]), atoi(word[3]));
        return;
    } else if (IS("mark", 2)) {
        char name[] = "ctf_team";
        ch = body(word[1]);
        if (get_mob_var(ch, name)) {
            fprintf(stderr, "a new body already has a team\n");
            exit(1);
        }
        team_variable(ch)->SetData(atol(word[2]));
        GET_HOME(ch) = atoi(word[2]);
        return;
    } else if (IS("bodies", 0) || IS("marked", 0)) {
        bodies(IS("marked", 0));
        return;
    } else if (IS("ends", 2)) {
        ends(body(word[1]), word[2]);
    } else if (IS("does", 2)) {
        typed_line(body(word[1]), unhex(word[2]));
    } else if (IS("room", 1)) {
        fprintf(answers, "%d\n", !!real_roomp(atoi(word[1])));
        return;
    } else if (IS("magic", 1)) {
        struct char_data *who = curr_character(player(word[1]));
        for (spevent_list *s = who->sp_list; s; s = s->next) {
            int rooms = 0;
            for (generic_list *r = s->sp_event->room_list; r; r = r->next)
                rooms++;
            fprintf(answers, "%d %d\n", s->sp_event->type, rooms);
        }
        return;
    } else if (IS("timers", 0)) {
        extern list_head pulse_events[PULSE_PER_MUD_HOUR], real_events;
        int waiting = 0, for_a_time = 0;

        for (int i = 0; i < PULSE_PER_MUD_HOUR; i++)
            for (list_element *each = pulse_events[i].first; each; each = each->next)
                waiting++;
        for (list_element *each = real_events.first; each; each = each->next)
            for_a_time++;
        fprintf(answers, "%d\n%d\n", waiting, for_a_time);
        return;
    } else if (IS("enforest", 1)) {
        struct char_data *who = curr_character(player(word[1]));
        spell_enforest(GetMaxLevel(who), who, SPELL_TYPE_SPELL, NULL, NULL);
    } else if (IS("rebuild", 1)) {
        room_num number = atoi(word[1]);

        if (!real_roomp(number))
            CreateOneRoom(number);
    } else if (IS("raze", 1)) {
        room_num number = atoi(word[1]), range[2] = {number, number};

        purge_one_room(number, real_roomp(number), range);
    } else if (IS("kind", 1)) {
        int kind = real_mobile(atoi(word[1])), there = 0;
        struct char_data *one;

        EACH_CHARACTER(iter, one)
            there += IS_NPC(one) && !IS_PC(one) && one->nr == kind;
        END_AITER(iter);
        fprintf(answers, "%d %d\n", mob_index[kind].number, there);
        return;
    } else if (IS("count", 1)) {
        fprintf(answers, "%d\n", obj_index[real_object(atoi(word[1]))].number);
        return;
    } else if (IS("guild", 1)) {
        guilds[2].guildflags = GUILD_ACTIVE;
        for (int i = 1; i <= atoi(word[1]); i++)
            glog((char *)"Zorbane", GUILD_DEPOSIT_GOLD, 10000 + i, 2);
        return;
    } else if (IS("opens", 1)) {
        guilds[atoi(word[1])].guildflags = GUILD_ACTIVE;
        return;
    } else if (IS("guilds", 0)) {
        bootguilds();
        return;
    } else if (IS("chest", 1)) {
        struct Guild *guild = &guilds[atoi(word[1])];

        fprintf(answers, "%lld %lld\n", guild->guildgold, guild->guildexp);
        return;
    } else if (IS("stirs", 1)) {
        struct room_data *room = real_roomp(atoi(word[1]));

        fprintf(answers, "%d\n", room->river_event || room->tele_event);
        return;
    } else if (IS("saved", 1)) {
        saved(word[1]);
        return;
    } else if (IS("rehash", 2)) {
        struct char_data *who = LoadChar(0, word[1], READ_ALL);

        if (who) {
            if (who->pwd)
                FREE(who->pwd);
            who->pwd = strdup(unhex(word[2]));
            SaveUnplayedChar(who);
            count_objects = FALSE;
            free_char(who);
            count_objects = TRUE;
        }
        return;
    } else if (IS("rename", 2)) {
        /* As do_string does it, for a god who is nowhere. */
        struct char_data *who = player(word[1]);
        const char *why = who ? RenameChar(who, word[2]) : "nobody";

        if (!why)
            do_save(who, "", 69);
        fprintf(answers, "%d\n", !why);
        return;
    } else if (IS("doorway", 1)) {
        struct char_data *who = player(word[1]);
        struct room_direction_data *door = real_roomp(who->in_room)->dir_option[0];
        struct descriptor_data *d = who->desc;

        bool writing = door && d && d->str == &door->general_description;
        if (!d || d->sstr || (d->str && !writing) || d->room_writer != (writing ? who : 0)) {
            fprintf(stderr, "session: unexpected editor at the north exit\n");
            exit(2);
        }
        fprintf(answers, "%d %d\n", !!HAS_GCMD(who, GCMD_REDIT), writing);
        if (door && door->general_description)
            put_text("door", door->general_description);
        else if (door)
            fputs("unwritten\n", answers);
        if (door)
            fprintf(answers, "%ld\n", door->to_room);
        return;
    } else if (IS("floor", 1)) {
        struct char_data *who = curr_character(player(word[1]));
        struct obj_data *thing = real_roomp(who->in_room)->contents;

        while (thing && !CAN_SEE_OBJ(who, thing))
            thing = thing->next_content;
        fprintf(answers, "%d\n", !!thing);
        return;
    } else if (IS("disk", 2)) {
        unsetenv("FILEOPS_FAIL");
        unsetenv("FILEOPS_KILL");
        if (strcmp(word[2], "-"))
            setenv(strcmp(word[1], "fails") ? "FILEOPS_KILL" : "FILEOPS_FAIL", word[2], 1);
        return;
    } else if (IS("writes", 1)) {
        struct descriptor_data *d = serving(atoi(word[1]));

        if (d && d->str)
            put_text("text", *d->str);
        else
            fprintf(answers, "nothing\n");
        return;
    } else if (IS("written", 1)) {
        /* Not by name: whoever has lost their link in this pulse controls nobody any more. */
        put_text("text", written[atoi(word[1])]);
        return;
    } else if (IS("spoil", 1)) {
        char path[256];

        sprintf(path, "players.d/%c/%s", LOWER(*word[1]), lower(word[1]));
        if (truncate(path, 10))
            perror(path);
        return;
    } else if (IS("copy", 2)) {
        char line[600];
        const char *from = word[1], *to = word[2];

        sprintf(line, "cp players.d/%c/%s ", LOWER(*from), lower(from));
        sprintf(line + strlen(line), "players.d/%c/%s", LOWER(*to), lower(to));
        if (system(line))
            perror(line);
        return;
    } else if (IS("send", 2)) {
        int i = atoi(word[1]);
        char *text = unhex(word[2]);

        if (clients[i].fd >= 0)
            if (send(clients[i].fd, text, strlen(text), MSG_NOSIGNAL) < 0 && !clients[i].gone)
                perror("send");
    } else if (IS("hangup", 1)) {
        int i = atoi(word[1]);

        if (clients[i].fd >= 0)
            close(clients[i].fd);
        clients[i].fd = -1;
    } else if (IS("reads", 2)) {
        clients[atoi(word[1])].reads = atoi(word[2]);
    } else if (IS("see", 0)) {
        /* Only the answer. */
    } else if (IS("pulse", 0)) {
        /* 1 and 2 are pulses in which nothing is due but timers. */
        pulse = 1;
        beat();
    } else if (IS("hour", 0)) {
        pulse = PULSE_PER_MUD_HOUR - 1;
        beat();
    } else if (IS("run", 1)) {
        for (int left = atoi(word[1]); left > 0; left--) {
            if (pulse >= PULSE_PER_MUD_HOUR - 2)
                pulse = 1;
            beat();
        }
    } else if (IS("learns", 3)) {
        ch = curr_character(body(word[1]));
        if (!ch->skills)
            SpaceForSkills(ch);
        learns(ch, atoi(word[2]), atoi(word[3]));
    } else if (IS("learned", 2)) {
        fprintf(answers, "%d\n", has_learned(curr_character(body(word[1])), atoi(word[2])));
        return;
    } else if (IS("rounds", 3)) {
        rounds(curr_character(body(word[1])), body(word[2]), atoi(word[3]));
    } else if (IS("set", 3)) {
        if (!set(word[1], word[2], atol(word[3])))
            fprintf(answers, "refused\n");
    } else if (n > 1 && !(ch = player(word[1])))
        fprintf(answers, "refused\n");
    else if (IS("do", 2))
        typed_line(curr_character(ch), unhex(word[2]));
    else if (IS("kill", 1))
        die(curr_character(ch));
    else if (IS("strikes", 1)) {
        struct char_data *acts = curr_character(ch);
        struct obj_data *with;
        int forms = 0;

        for (struct affected_type *af = acts->affected; af; af = af->next)
            forms += af->type == SKILL_FORM;
        fprintf(answers, "%d\n%d\n", GetWeaponType(acts, &with), forms);
        return;
    }
    else if (IS("gone", 1))
        extract_char(curr_character(ch));
    else if (IS("shape", 2))
        spell_poly_self(GetMaxLevel(ch), ch, SPELL_TYPE_SPELL,
                        make_mobile(atoi(word[2]), VIRTUAL), 0, SPELL_POLY_SELF);
    else if (IS("tree", 1))
        spell_poly_self(GetMaxLevel(ch), ch, SPELL_TYPE_SPELL, make_mobile(VMOB_DRUID_TREE, VIRTUAL),
                        0, SPELL_TREE);
    else if (IS("under", 4)) {
        struct affected_type af = {};

        af.type = atoi(word[2]);
        af.duration = 20;
        af.location = atoi(word[3]);
        af.modifier = atol(word[4]);
        affect_to_char(curr_character(ch), &af);
    } else if (IS("free", 1)) {
        struct char_data *acts = curr_character(ch);

        while (acts->affected)
            affect_remove(acts, acts->affected);
    }
    else if (IS("lessons", 3))
        lessons(curr_character(ch), word[2], atoi(word[3]), body("teacher"));
    else if (IS("breaks", 1)) {
        fprintf(answers, "%d\n", (int)curr_character(ch)->skills[SKILL_DOORBASH].learned);
        return;
    }
    else if (IS("fails", 1))
        LearnFromMistake(curr_character(ch), SKILL_DOORBASH, 0, 90);
    else if (IS("charmed", 2)) {
        struct char_data *acts = curr_character(ch), *by = body(word[2]);

        add_follower(acts, by, 0);
        MakeCharmed(by, acts, GetMaxLevel(by), SPELL_CHARM, 0);
    } else if (IS("becomes", 2)) {
        struct char_data *into = monster(word[2]);

        char_from_room(into);
        spell_poly_self(GetMaxLevel(ch), ch, SPELL_TYPE_SPELL, into, 0, SPELL_POLY_SELF);
        if (into->in_room == NOWHERE)
            char_to_room(into, ch->in_room);
    } else if (IS("empties", 1)) {
        struct char_data *acts = curr_character(ch);

        while (acts->carrying)
            extract_obj(acts->carrying);
    } else if (IS("give", 2))
        obj_to_char(make_object(atoi(word[2]), VIRTUAL | NORAND), curr_character(ch));
    else if (IS("inside", 2))
        obj_to_obj(make_object(atoi(word[2]), VIRTUAL | NORAND), curr_character(ch)->carrying);
    else if (IS("wane", 1)) {
        for (struct obj_data *obj = curr_character(ch)->carrying; obj; obj = obj->next_content)
            if (obj->corpse_timer)
                obj->obj_flags.timer = 1;
    } else if (IS("place", 2)) {
        /* Where they are, also in a shape. Their own body waits for them. */
        char_from_room(curr_character(ch));
        char_to_room(curr_character(ch), atoi(word[2]));
    } else if (IS("page", 2)) {
        page_string(curr_character(ch)->desc, unhex(word[2]), 1);
    } else if (IS("write", 2)) {
        struct descriptor_data *d = curr_character(ch)->desc;
        char **text = &written[client_of(d)];

        if (*text)
            FREE(*text);
        *text = 0;
        begin_text(d, text, atoi(word[2]));
    } else if (IS("tear", 1)) {
        char **text = &written[client_of(curr_character(ch)->desc)];

        stop_writing_in(text, sizeof(*text));
        if (*text)
            FREE(*text);
    } else {
        fprintf(stderr, "session: what is %s?\n", word[0]);
        exit(2);
    }
    report();
}

/* Whoever hangs in a request ends by SIGPROF, after a minute of work. */
static void work_at_most(int seconds)
{
    struct itimerval left = {{0, 0}, {seconds, 0}};

    setitimer(ITIMER_PROF, &left, 0);
}

int main(void)
{
    char line[1 << 17];

    /* The server writes what it likes to its standard output. */
    answers = fdopen(dup(1), "w");
    dup2(2, 1);
    /* game_loop takes new connections from here, and never reads it: see select. */
    FILE *requests = fdopen(dup(0), "r");
    close(0);
    open("/dev/null", O_RDONLY);

    srandom(1);
    init_mm();
    open_statlog("/dev/null");
    slownames = 1;
    AUTH_PLAYER = 0;
    list_init(&descriptor_list, 0);
    signal_setup();
    init_pages();
    boot_db();
    fprintf(answers, "ready\n\n");
    fflush(answers);
    while (fgets(line, sizeof(line), requests)) {
        line[strcspn(line, "\n")] = 0;
        work_at_most(60);
        answer(line);
        work_at_most(0);
        fputc('\n', answers);
        fflush(answers);
    }
    return 0;
}
