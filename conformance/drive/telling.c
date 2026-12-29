/* Who reads what in the C++ server, without the rest of the game: this program has the server's own
 * comm.c, and is linked with its other objects (compile::driver). What comm.c hands on is written
 * down instead: what a monster's program notices, and the server's log.
 *
 * Its input is a request on each line: those of land.h, and
 *
 *   connect C WRITES             C plays from now on; -1 is somebody at the login, whom nobody tells
 *   act TO FLAGS ACTOR ITEM KIND OTHER PART...
 *                                act() with a TO_* of comm.h. FLAGS: 1 hides it from who does not see
 *                                the actor, 2 is ACT_FELT, 4 is MOBTrigger = FALSE. ITEM is -1 for
 *                                none. KIND says what OTHER is: "none", "character", "item" or
 *                                "text". A PART is c:TEXT, which the game wrote, or t:TEXT, which was
 *                                typed and goes through escape()
 *   send HOW A B TEXT            the function send_to_HOW, for the character or room A but for B
 *   colored SEES TEXT            format_string, for somebody who sees colors or not
 *   fits FIRST SECOND            what bounded.h leaves of these two texts in an array of 8 bytes, see
 *                                fits() below
 *   come HOW C ROOM              C comes into the room: "alone" with char_to_room, or with do_move
 *                                ("walk", with their mount if they have one), do_goto ("goto") or
 *                                RawSummon ("summon"), by the last character, who has to be there
 *   magic                        [the AFF_* of everybody], [the five effects of every item]
 *   follow C LEADER              C follows LEADER, and nobody is told
 *   charm C LEADER               C obeys LEADER from now on, if they can follow: the end of spell_charm
 *   wears_off C                  the effect that charms C is over: affect_event
 *   part C                       C loses their link and those who followed them go their own way
 *   gone C                       C leaves the world: extract_char. Nothing can be asked of them again
 *   company                      for everybody whom they follow, who follows them from the head of the
 *                                list, who told them something last, and what charms them: the skill,
 *                                the hours, the mana, the bonus and who did it. Then their ACT_*, and
 *                                the coins in their hand
 *   blocks C CHANNELS            the COM_* that C does not listen to
 *   guild C N                    C has the number N for their guild, or 0 for none. From 1 to 25
 *                                there is one then, with the name "G" and the number
 *   closes N                     there is no guild N any more
 *   duels                        [PKILLABLE, for everybody whether they have agreed to be attacked, for
 *                                every item whether nobody may loot it]
 *   quests N                     whether the gods have quests on
 *   announce WHAT TEXT           what is said of an "auction" or a "vote"
 *   voices                       [whether quests are on, for everybody the channels that they do not
 *                                listen to, their mana, and the item that they write on or -1]
 *   casts SPELL C                the function of the spell with this number, as C casts it for nobody
 *   pulses N                     so many pulses of events (event_process), from the next one on
 *   later N                      one pulse N seconds later
 *   grounds                      [the sector and the ROOM_* of every room]
 *   indoors ROOM IS              the room is INDOORS from now on, or not
 *   held                         how many bytes of memory are in use
 *   seed N                       srandom()
 *   do COMMAND C TEXT            C types a command, by its whole name, and TEXT after it. Nobody
 *                                hears the line first, and who may use the command is not looked at
 *   sky HOUR DAY MONTH SKY CHANGE  what the clock and the weather are
 *   titles                       prints both titles for every class and level from 1 to 255
 *   texts DIR                    reads the news, the help and the other files of texts in DIR
 *   next C                       C presses return, for the next page of what is shown to them
 *   deeds DIR                    reads the files of texts in DIR, and prints them: one more line of
 *                                JSON
 *
 *   grow                         plants grow as they do twice a day
 *
 *   saves DIR                    reads the saves of all players in DIR/players.d, as at the start
 *   shelf DIR                    the files of boards and of letters are in DIR from now on
 *   is_board N NUMBER            item N is a board, of the kind with this number
 *   board CMD C TEXT             C types the command with this number and TEXT behind it, for the first
 *                                board on the floor. "takes" is among the events if it takes it
 *   posts C TEXT                 C has written all of this on a board, and ends it
 *
 * and those of shops.h, bank.h, things.h, guildhall.h, keeps.h, mail.h, rent.h, counters.h, hero.h and stat.h.
 *
 * "shelf", "is_board", "follow", "indoors", "seed" and those that make the land answer "done". All others answer with a line of
 * JSON:
 * what everybody read and what else happened, in order, or the text. Last is for how many pulses
 * whoever typed a command has to wait (WAIT_STATE), if at all. Of what happens when somebody
 * comes, only what is told of magic that fades. A monster of kind 1 has a program that notices what
 * is done, and one of kind 0 a special procedure that does nothing. */

#define main server_main
#include "main.c"
#undef main
#include "draws.h"

#include "act.h"
#include "board.h"
#include "constants.h"
#include "events.h"
#include "magicutils.h"
#include "proto.h"
#include "race.h"
#include "spell_util.h"
#include "land.h"
#include "company.h"
#ifdef __APPLE__
#include <malloc/malloc.h>
static size_t bytes_held(void) { return mstats().bytes_used; }
#define __THROW
#else
#include <malloc.h>
static size_t bytes_held(void) { return mallinfo2().uordblks; }
#endif

int RawMove(struct char_data *ch, int dir);
int affect_event(struct affected_type *aff, int now);

enum { MOST_EVENTS = 8192, NOW = 1749999990 };

static time_t clock_now = NOW;

time_t time(time_t *out) __THROW
{
    if (out) *out = clock_now;
    return clock_now;
}

static int connections, events;
static struct descriptor_data *connection[MOST];
/* `text` belongs to a queue, or to nobody. */
static struct happened {
    const char *kind;
    char *text;
    struct char_data *who, *actor;
    struct obj_data *item;
    void *other;
} happened[MOST_EVENTS];

static struct happened *new_event(const char *kind, const char *text)
{
    if (events == MOST_EVENTS) abort();
    struct happened *e = &happened[events++];
    memset(e, 0, sizeof *e);
    e->kind = kind;
    e->text = (char *)malloc(strlen(text) + 1);
    strcpy(e->text, text);
    return e;
}

/* write_to_q copies with this, and nothing else does while a request is answered. Whose queue it is
 * in is looked up afterwards. */
static char *copied(const char *text) { return new_event("read", text)->text; }
static void logged(const char *text) { new_event("log", text); }
/* A zone that was swept is filled again. Nothing belongs into those of a land. */
static void told_reset(int zone, int)
{
    char number[16];
    sprintf(number, "%d", zone);
    new_event("wake", number);
    zone_table[zone].swapped = 0;
}
/* What somebody found no help on: the server has a file of its own for it. */
static void no_help(const char *text)
{
    char *line = (char *)malloc(strlen(text) + 32);
    sprintf(line, "No help on: %s", text);
    logged(line);
    free(line);
}
/* do_terrain logs where a room is in memory, which nobody can compare. */
static void told_log(const char *text) { new_event(strncmp(text, "Illegal", 7) ? "log" : "mistake", text); }
/* A mistake in the game's own texts: the server tells its log and its gods. */
static void reported(const char *text, int = 0) { new_event("mistake", text); }

static void noticed(char *text, struct char_data *mob, struct char_data *ch, struct obj_data *obj,
                    void *other)
{
    if (!IS_NPC(mob) || !(mob_index[mob->nr].progtypes & ACT_PROG)) return;
    struct happened *e = new_event("saw", text);
    e->who = mob;
    e->actor = ch;
    e->item = obj;
    e->other = other;
}

/* The server's inet.h declares these otherwise than the system, and nobody uses them. */
#define inet_addr inet_addr_for_telling
#define inet_network inet_network_for_telling
#define inet_makeaddr inet_makeaddr_for_telling
#define inet_lnaof inet_lnaof_for_telling
#define inet_netof inet_netof_for_telling
/* db.h and spells.h define these each time that they are included. */
#define ban_list_element ban_list_element_for_telling
#define special_affect_type special_affect_type_for_telling
#define specialaffects specialaffects_for_telling
#undef strdup
#define strdup copied
#define slog logged
#define log_msg reported
#define mprog_act_trigger noticed
#include "comm.c"
#undef mprog_act_trigger
#undef log_msg
#undef slog
#undef strdup
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#define ban_list_element ban_list_element_for_socials
#define special_affect_type special_affect_type_for_socials
#define specialaffects specialaffects_for_socials
#include "act.social.c"
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#define ban_list_element ban_list_element_for_info
#define special_affect_type special_affect_type_for_info
#define specialaffects specialaffects_for_info
#define attack_hit_type attack_hit_type_for_info
#define slog logged
#define file_log(text, file) no_help(text)
#define log_msg told_log
#include "act.info.c"
#undef log_msg
#undef file_log
#undef slog
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
#define ban_list_element ban_list_element_for_relations
#define special_affect_type special_affect_type_for_relations
#define specialaffects specialaffects_for_relations
#define attack_hit_type attack_hit_type_for_relations
#define reset_zone told_reset
#include "db.relate.c"
#undef reset_zone
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
/* What somebody says is for the programs of monsters and of the room. The server has three functions
 * for them, which it calls one after the other. */
static void spoken(char *text, struct char_data *ch) { new_event("said", text)->actor = ch; }
static void spoken_again(char *text, struct char_data *ch)
{
    struct happened *last = &happened[events - 1];
    if (last->actor != ch || strcmp(last->text, text)) abort();
}
#define ban_list_element ban_list_element_for_speech
#define special_affect_type special_affect_type_for_speech
#define specialaffects specialaffects_for_speech
#define mprog_speech_trigger spoken
#define mprog_speech_trigger2 spoken_again
#define rprog_speech_trigger spoken_again
#include "act.comm.c"
#undef rprog_speech_trigger
#undef mprog_speech_trigger2
#undef mprog_speech_trigger
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
/* do_split tells the log. */
#define ban_list_element ban_list_element_for_other
#define special_affect_type special_affect_type_for_other
#define specialaffects specialaffects_for_other
/* trackchar.h declares these again. The second one hands on to the first, which is the server's. */
#define TrackingSystem TrackingSystemForOther
#define CharTrackerNode CharTrackerNodeForOther
#define CharTrackerIgnoreNode CharTrackerIgnoreNodeForOther
#define CharTrackerIgnore CharTrackerIgnoreForOther
#define CharTrackerGroup CharTrackerGroupForOther
#define CharTracker CharTrackerForOther
#define log_msg logged
#include "act.other.c"
#undef log_msg
#undef CharTrackerNode
#undef CharTrackerIgnoreNode
#undef CharTrackerIgnore
#undef CharTrackerGroup
#undef CharTracker
#undef TrackingSystem
CharTrackerForOther::CharTrackerForOther() {}
CharTrackerForOther::~CharTrackerForOther() {}
int CharTrackerForOther::UpdateCharFull(char_data *ch) { return TrackingSystem.UpdateCharFull(ch); }
CharTrackerForOther TrackingSystemForOther;
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#include "guilds.h"
#include "cmdtab.h"
#include "shops.h"
#define ban_list_element ban_list_element_for_rooms
#define special_affect_type special_affect_type_for_rooms
#define specialaffects specialaffects_for_rooms
#undef attack_hit_type
#define attack_hit_type attack_hit_type_for_rooms
#define log_msg logged
#include "spec_rooms.c"
#undef log_msg
#undef attack_hit_type
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
/* What somebody has taken can be a matter for the log. */
#define ban_list_element ban_list_element_for_things
#define special_affect_type special_affect_type_for_things
#define specialaffects specialaffects_for_things
#define attack_hit_type attack_hit_type_for_things
#define slog logged
#define log_msg logged
#include "act.obj1.c"
#undef slog
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
/* So can what is in food. */
#define ban_list_element ban_list_element_for_meals
#define special_affect_type special_affect_type_for_meals
#define specialaffects specialaffects_for_meals
#define attack_hit_type attack_hit_type_for_meals
#include "act.obj2.c"
#undef log_msg
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type
/* 0 if nobody can be saved: the files of players are not here. */
static int disk_works;
/* A single refusal, at the first or the second write of an online handover. */
static int refusal_at;

static int told_write(struct char_data *ch, FILE *, FILE *, struct hero_entry *)
{
    if (!disk_works || (refusal_at > 0 && --refusal_at == 0)) return 1;
    new_event("save", ch->in_room == AUTO_RENT ? "" : "here")->who = ch;
    return 0;
}
static void told_extract(struct char_data *ch) { new_event("gone", "")->who = ch; }
static void told_timers(struct char_data *ch) { new_event("timers", "")->who = ch; }

#undef attack_hit_type
#define ban_list_element ban_list_element_for_saves
#define special_affect_type special_affect_type_for_saves
#define specialaffects specialaffects_for_saves
#define attack_hit_type attack_hit_type_for_saves
#define write_player told_write
#define extract_char told_extract
#define spevent_remove_all_char told_timers
/* trackchar.h declares these a third time. The list of who comes from the same address has a driver of
 * its own: nothing is written into this one. */
#define TrackingSystem TrackingSystemForSaves
#define CharTrackerNode CharTrackerNodeForSaves
#define CharTrackerIgnoreNode CharTrackerIgnoreNodeForSaves
#define CharTrackerIgnore CharTrackerIgnoreForSaves
#define CharTrackerGroup CharTrackerGroupForSaves
#define CharTracker CharTrackerForSaves
/* A player's save goes into a file without a name, and into no folder. install_save() is in this file as well, which
 * puts all others in their place. Those of the boards, the letters and the guilds are real, for a test that reads
 * them. */
#include <fcntl.h>
#include <unistd.h>
static bool is_real(const char *file)
{
    return strstr(file, ".messages") || !strncmp(file, "mail/", 5) || !strncmp(file, "guilds.", 7);
}
static FILE *open_new(const char *file, const char *how) { return is_real(file) ? fopen(file, how) : tmpfile(); }
static int remove_file(const char *file) { return is_real(file) ? unlink(file) : 0; }
#include <errno.h>
/* An error at rename does not tell us which of the two names survived.
 * Make precisely one already requested delivery report such an error. */
static int post_report = -1;
static int move_file(const char *from, const char *to)
{
    if (post_report >= 0 && !strncmp(to, "mail/", 5)) {
        const int went = post_report;
        post_report = -1;
        if (went && rename(from, to)) abort();
        errno = EIO;
        return -1;
    }
    return is_real(to) ? rename(from, to) : 0;
}
#define fopen(name, how) open_new(name, how)
#define unlink(name) remove_file(name)
#define fsync(file) 0
#define rename(from, to) move_file(from, to)
#define open(folder, how) 0
#define close(file) (void) 0
#include "recept.c"
#undef close
#undef open
#undef rename
#undef fsync
#undef unlink
#undef fopen
#undef CharTrackerNode
#undef CharTrackerIgnoreNode
#undef CharTrackerIgnore
#undef CharTrackerGroup
#undef CharTracker
#undef TrackingSystem
CharTrackerForSaves::CharTrackerForSaves() {}
CharTrackerForSaves::~CharTrackerForSaves() {}
int CharTrackerForSaves::UpdateCharFull(char_data *) { return 0; }
void CharTrackerForSaves::DeleteCharConst(const char *) {}
void CharTrackerForSaves::RenameChar(const char *, const char *) {}
CharTrackerForSaves TrackingSystemForSaves;
#undef spevent_remove_all_char
#undef extract_char
#undef write_player
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element
#include "bank.h"
/* Those who have a save and are not in the game. */
static char saved_name[MOST][32];
static int saved_names;
static struct char_data *told_load(struct char_data *, const char *name, int)
{
    for (int i = 0; i < saved_names; i++)
        if (!strcasecmp(saved_name[i], name)) return (struct char_data *)calloc(1, sizeof(struct char_data));
    return 0;
}
static void told_free(struct char_data *ch) { free(ch); }
#define ban_list_element ban_list_element_for_mail
#define special_affect_type special_affect_type_for_mail
#define specialaffects specialaffects_for_mail
#define slog logged
#define LoadChar told_load
#define free_char told_free
#include "mail.c"
#undef free_char
#undef LoadChar
#undef slog
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#include "things.h"
#define ban_list_element ban_list_element_for_guilds
#define special_affect_type special_affect_type_for_guilds
#define specialaffects specialaffects_for_guilds
#define log_msg logged
#include "guilds.c"
#undef log_msg
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#include "guildhall.h"
#include "keeps.h"
#include "mail.h"
#include "rent.h"
#include "counters.h"
#define log_msg logged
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
#undef log_msg
#include "hero.h"
#include "stat.h"

extern int questinfo;

/* ---- What happened ---- */

/* The queues are empty after it. */
static void find_who_reads(void)
{
    for (int c = 0; c < connections; c++) {
        struct txt_q *queue = &connection[c]->output;
        for (struct txt_block *block = queue->head, *next; block; block = next) {
            for (int i = 0; i < events; i++)
                if (happened[i].text == block->text) happened[i].who = connection[c]->character;
            next = block->next;
            free(block);
        }
        queue->head = queue->tail = 0;
    }
}

static void tell_events(void)
{
    find_who_reads();
    putchar('[');
    for (int i = 0; i < events; i++) {
        struct happened *e = &happened[i];
        printf(i ? ",[\"%s\"," : "[\"%s\",", e->kind);
        put_text(e->text);
        printf(",%d,%d,%d,", character(e->who), character(e->actor), item(e->item));
        if (item(e->other) >= 0) printf("[\"item\",%d]]", item(e->other));
        else if (e->other) printf("[\"character\",%d]]", character(e->other));
        else printf("null]");
        free(e->text);
    }
    printf("]\n");
    events = 0;
}

/* ---- The requests ---- */

static int nothing(void *me, struct char_data *ch, int cmd, char *arg, int type) { return FALSE; }

static void forget(void)
{
    clock_now = NOW;
    InitBoards();
    saved_names = disk_works = 0;
    list_init(&descriptor_list, 0);
    connections = events = 0;
    MOBTrigger = TRUE;
    questinfo = 0;
    PKILLABLE = 1;
    mob_index[1].progtypes = ACT_PROG;
    mob_index[0].func = nothing;
}

/* -1 is none. */
static struct char_data *somebody(long n) { return n < 0 ? 0 : who[n]; }

static void connect(void)
{
    static char *page;
    struct descriptor_data *d;
    if (connections == MOST) exit(3);
    CREATE(d, struct descriptor_data, 1);
    d->character = somebody(number());
    d->connected = d->character ? CON_PLYNG : CON_NME;
    d->str = number() ? &page : 0;
    if (d->character) d->character->desc = d;
    list_push(&descriptor_list, &d->link);
    connection[connections++] = d;
}

static void do_act(void)
{
    static char all[MAX_STRING_LENGTH * 4];
    long to = number(), flags = number();
    struct char_data *actor = who[number()];
    long obj = number();
    struct obj_data *with = obj < 0 ? 0 : what[obj];
    char *kind = word(), *other = word(), *part;

    *all = 0;
    while ((part = strtok(0, " \n"))) {
        char *is = unhex(part + 2);
        strcat(all, *part == 't' ? escape(is) : is);
    }
    MOBTrigger = !(flags & 4);
    if (flags & 2) to |= ACT_FELT;
    bool hide = flags & 1;
    if (!strcmp(kind, "none")) act(all, hide, actor, with, 0, to);
    else if (!strcmp(kind, "character")) act(all, hide, actor, with, who[atol(other)], to);
    else if (!strcmp(kind, "item")) act(all, hide, actor, with, what[atol(other)], to);
    else act(all, hide, actor, with, (const char *)unhex(other), to);
    tell_events();
}

static void do_send(void)
{
    char *how = word();
    long a = number(), b = number();
    char *line = text();

    if (!strcmp(how, "char")) send_to_char(line, who[a]);
    else if (!strcmp(how, "char_formatted")) send_to_char_formatted(line, who[a]);
    else if (!strcmp(how, "all")) send_to_all(line);
    else if (!strcmp(how, "all_regardless")) send_to_all_regardless(line);
    else if (!strcmp(how, "outdoor")) send_to_outdoor(line);
    else if (!strcmp(how, "indoor")) send_to_indoor(line);
    else if (!strcmp(how, "except")) send_to_except(line, who[a]);
    else if (!strcmp(how, "room")) send_to_room(line, first_room + a);
    else if (!strcmp(how, "room_formatted")) send_to_room_formatted(line, first_room + a);
    else if (!strcmp(how, "room_except")) send_to_room_except(line, first_room + a, who[b]);
    else if (!strcmp(how, "room_except_formatted"))
        send_to_room_except_formatted(line, first_room + a, who[b]);
    else {
        fprintf(stderr, "there is no send_to_%s\n", how);
        exit(2);
    }
    tell_events();
}

static void do_colored(void)
{
    static char out[MAX_STRING_LENGTH * 8];
    long sees = number();
    format_string(text(), out, sees);
    put_text(out);
    putchar('\n');
    events = 0;
}

/* The first text alone (strcpy), with the second behind it (strcat), and both at once (sprintf),
 * into an array of 8 bytes; how many bytes sprintf says that it wrote; and what lies behind the
 * array. Then the same three through a pointer to an array that has room for all of it. Last, what is
 * in the array of 8 bytes after both texts are there and it is written from itself: from its third
 * byte on by strcpy, behind itself by strcat, and by sprintf between two brackets and from its third
 * byte on. */
static void fits(void)
{
    struct { char text[8], behind[8]; } small = { "", "behind" };
    char big[MAX_STRING_LENGTH], *pointer = big;
    char *first = text(), *second = text();

    putchar('[');
    put_text(strcpy(small.text, first)), putchar(',');
    put_text(strcat(small.text, second)), putchar(',');
    int length = sprintf(small.text, "%s%s", first, second);
    put_text(small.text), printf(",%d,", length);
    put_text(small.behind), putchar(',');
    put_text(strcpy(pointer, first)), putchar(',');
    put_text(strcat(pointer, second)), putchar(',');
    length = sprintf(pointer, "%s%s", first, second);
    put_text(pointer), printf(",%d,", length);
    #define AGAIN sprintf(small.text, "%s%s", first, second)
    char *third = small.text + 2;
    if (AGAIN < 2) third = small.text;
    put_text(strcpy(small.text, third)), putchar(',');
    AGAIN;
    put_text(strcat(small.text, small.text)), putchar(',');
    AGAIN;
    sprintf(small.text, "(%s)", small.text);
    put_text(small.text), putchar(',');
    AGAIN;
    sprintf(small.text, "%s%s", third, small.text);
    put_text(small.text), putchar(',');
    #undef AGAIN
    put_text(small.behind), printf("]\n");
}

static void do_command(void)
{
    char *command = word();
    struct char_data *ch = who[number()];
    char *argument = text();
    struct command_info *info = cmd_list;
    while (info->name && strcmp(info->name, command)) info++;
    if (!info->name) {
        fprintf(stderr, "there is no command %s\n", command);
        exit(2);
    }
    for (int c = 0; c < connections; c++) connection[c]->wait = 0;
    info->command_pointer(ch, argument, info->index);
    for (int c = 0; c < connections; c++) {
        if (!connection[c]->wait) continue;
        char pulses[16];
        sprintf(pulses, "%d", connection[c]->wait);
        new_event("waits", pulses)->who = connection[c]->character;
    }
    tell_events();
}

/* Nobody reads a text that is left out, just as an empty one. */
static void put_read(const char *text) { put_text(text ? text : ""); }

static void put_blow(const struct msg_type *blow)
{
    printf(",[");
    put_read(blow->attacker_msg);
    putchar(',');
    put_read(blow->victim_msg);
    putchar(',');
    put_read(blow->room_msg);
    putchar(']');
}

static void read_deeds(void)
{
    if (chdir(word())) exit(2);
    soc_mess_list = 0;
    list_top = -1;
    boot_social_messages();
    memset(pose_messages, 0, sizeof pose_messages);
    boot_pose_messages();
    load_messages();

    printf("[[");
    for (int i = 0; i <= list_top; i++) {
        const struct social_messg *is = &soc_mess_list[i];
        const char *texts[] = {is->char_no_arg, is->others_no_arg, is->char_found, is->others_found,
                               is->vict_found,  is->not_found,     is->char_auto,  is->others_auto};
        printf("%s[%d,%d,%d,%s", i ? "," : "", is->act_nr, is->hide != 0, is->min_victim_position,
               find_action(is->act_nr) == i ? "true" : "false");
        /* What stands behind none is whatever was in the memory. */
        for (int t = 0; t < (is->char_found ? 8 : 3); t++) {
            putchar(',');
            /* Without this one, a name behind the command is not looked at. */
            if (t == 2 && !texts[t]) printf("null");
            else put_read(texts[t]);
        }
        putchar(']');
    }
    printf("],[");
    for (int i = 0; pose_messages[i].level >= 0; i++) {
        printf("%s[%d", i ? "," : "", pose_messages[i].level);
        for (int c = 0; c < 4; c++) {
            putchar(',');
            put_read(pose_messages[i].poser_msg[c]);
            putchar(',');
            put_read(pose_messages[i].room_msg[c]);
        }
        putchar(']');
    }
    printf("],[");
    for (int i = 0; i < MAX_MESSAGES && fight_messages[i].msg; i++) {
        const struct message_type *is = fight_messages[i].msg;
        printf("%s[%d,%d", i ? "," : "", fight_messages[i].a_type,
               fight_messages[i].number_of_attacks);
        put_blow(&is->die_msg);
        put_blow(&is->miss_msg);
        put_blow(&is->hit_msg);
        put_blow(&is->god_msg);
        putchar(']');
    }
    printf("]]\n");
}

/* ---- Somebody comes into a room ---- */

/* What do_look and those who greet them have to say is not asked for here. */
static void forget_all_but(const char *start)
{
    int kept = 0;
    find_who_reads();
    for (int i = 0; i < events; i++) {
        if (!strncmp(happened[i].text, start, strlen(start))) happened[kept++] = happened[i];
        else free(happened[i].text);
    }
    events = kept;
}

static void give_up(const char *why)
{
    fprintf(stderr, "%s\n", why);
    exit(2);
}

static void walk(struct char_data *ch, long room)
{
    static char nothing[1];
    struct room_direction_data way, **there = &room_db[ch->in_room]->dir_option[0];
    memset(&way, 0, sizeof way);
    way.keyword = way.general_description = nothing;
    way.key = -1;
    way.to_room = room;
    *there = &way;
    GET_MOVE(ch) = 100;
    if (MOUNTED(ch)) GET_MOVE(MOUNTED(ch)) = 100;
    if (!RawMove(ch, 0)) give_up("they do not walk");
    *there = 0;
}

static void come(void)
{
    char *how = word(), number_of[16];
    struct char_data *ch = who[number()];
    long room = first_room + number();

    if (!strcmp(how, "alone")) {
        if (ch->in_room != NOWHERE) char_from_room(ch);
        char_to_room(ch, room);
    } else if (!strcmp(how, "walk")) walk(ch, room);
    else if (!strcmp(how, "goto")) {
        sprintf(number_of, "%ld", room);
        do_goto(ch, number_of, 0);
    } else if (!strcmp(how, "summon")) RawSummon(ch, who[characters - 1]);
    else give_up("nobody comes like this");
    if (ch->in_room != room) give_up("they did not come");
    forget_all_but("Some magic fades away from ");
    tell_events();
}

static void magic(void)
{
    printf("[[");
    for (int c = 0; c < characters; c++)
        printf(c ? ",%lu" : "%lu", who[c] ? AFF_FLAGS(who[c]) : 0);
    printf("],[");
    for (int i = 0; i < items; i++) {
        printf(i ? ",[" : "[");
        for (int j = 0; j < MAX_OBJ_AFFECT; j++)
            printf(j ? ",[%d,%ld]" : "[%d,%ld]", what[i]->affected[j].location,
                   (long)what[i]->affected[j].modifier);
        printf("]");
    }
    printf("]]\n");
}

static void put_titles(void)
{
    for (int c = 0; c <= MAX_LEVEL_IND; c++)
        for (int level = 1; level <= ABS_MAX_LVL; level++)
            if (!titles[c][level].title_m || !titles[c][level].title_f) {
                fprintf(stderr, "missing title of class %d at level %d\n", c, level);
                exit(2);
            }
    for (int c = 0; c <= MAX_LEVEL_IND; c++)
        for (int level = 1; level <= ABS_MAX_LVL; level++) {
            printf(c || level > 1 ? "," : "[");
            put_text(titles[c][level].title_m);
            putchar(',');
            put_text(titles[c][level].title_f);
        }
    printf("]\n");
}

static void read_texts(void)
{
    if (chdir(word())) exit(2);
    file_to_string(NEWS_FILE, news, sizeof(news));
    file_to_string(POLICY_FILE, policy, sizeof(policy));
    file_to_string(CREDITS_FILE, credits, sizeof(credits));
    file_to_string(MOTD_FILE, motd, sizeof(motd));
    file_to_string(IMOTD_FILE, imotd, sizeof(imotd));
    file_to_string(HELP_PAGE_FILE, help, sizeof(help));
    file_to_string(INFO_FILE, info, sizeof(info));
    file_to_string(TWSTORY_FILE, twstory, sizeof(twstory));
    if (help_index) delete_help_index();
    build_help_index();
    if (zonehelplist.data) destroy_string_block(&zonehelplist);
    boot_zoneh();
    puts("done");
}

static void wears_off(void)
{
    struct affected_type *af = who[number()]->affected;
    while (af && !IS_SET(af->bitvector, AFF_CHARM)) af = af->next;
    if (!af) give_up("nothing charms them");
    event_cancel(&af->timer, 0);
    /* Without a caster it is over at once. */
    af->caster = 0;
    affect_event(af, 0);
    tell_events();
}

static void gone(void)
{
    long n = number();
    /* extract_char does this first, too, and it is all that they read of it. */
    die_follower(who[n]);
    find_who_reads();
    for (int c = 0; c < connections; c++) {
        if (connection[c]->character != who[n]) continue;
        connection[c]->character = 0;
        connection[c]->connected = CON_NME;
        who[n]->desc = 0;
    }
    extract_char(who[n]);
    tell_events();
    who[n] = 0;
}

static void casts(void)
{
    struct spell_info *spell = spell_by_number(number());
    struct char_data *ch = who[number()];
    (*spell->spell_pointer)(GetMaxLevel(ch), ch, "", SPELL_TYPE_SPELL, 0, 0);
    tell_events();
}

static void pulses(long n)
{
    for (; n > 0; n--) {
        pulse = (pulse + 1) % PULSE_PER_MUD_HOUR;
        event_process(pulse);
    }
    tell_events();
}

static void grounds(void)
{
    for (int r = 0; r < rooms; r++) {
        struct room_data *rp = room_db[first_room + r];
        printf(r ? ",[%d,%lu]" : "[[%d,%lu]", rp->sector_type, (unsigned long)rp->room_flags);
    }
    printf("]\n");
}

static void indoors(void)
{
    struct room_data *rp = room_db[first_room + number()];
    if (number()) SET_BIT(rp->room_flags, INDOORS);
    else REMOVE_BIT(rp->room_flags, INDOORS);
}

static void company(void)
{
    printf("[");
    for (int c = 0; c < characters; c++) {
        if (!who[c]) {
            printf(c ? ",null" : "null");
            continue;
        }
        printf(c ? ",[%d,[" : "[%d,[", character(who[c]->master));
        for (struct follow_type *k = who[c]->followers; k; k = k->next)
            printf(k == who[c]->followers ? "%d" : ",%d", character(k->follower));
        printf("],");
        if (who[c]->reply) put_text(who[c]->reply);
        else printf("null");
        printf(",[");
        const char *before = "";
        for (struct affected_type *af = who[c]->affected; af; af = af->next) {
            if (!IS_SET(af->bitvector, AFF_CHARM)) continue;
            printf("%s[%d,%d,%d,%d,%d]", before, af->type, af->duration, af->mana_cost,
                   af->save_bonus, character(af->caster));
            before = ",";
        }
        printf("],%lu,%d]", (unsigned long)who[c]->specials.mob_act, in_hand(who[c]));
    }
    printf("]\n");
}

static void guild(void)
{
    struct char_data *ch = who[number()];
    long n = number();
    ch->player.guildinfo.makenew(n);
    if (n < 1 || n > MAXGUILD) return;
    guilds[n].guildflags = GUILD_ACTIVE;
    sprintf(guilds[n].guildname, "G%ld", n);
}

static void duels(void)
{
    printf("[%d,[", PKILLABLE);
    for (int c = 0; c < characters; c++)
        printf(c ? ",%s" : "%s", who[c]->player.pkillinfo.flags & CAN_PKILL ? "true" : "false");
    printf("],[");
    for (int i = 0; i < items; i++) printf(i ? ",%s" : "%s", what[i]->obj_flags.no_loot ? "true" : "false");
    printf("]]\n");
}

static void announce(void)
{
    bool of_vote = !strcmp(word(), "vote");
    (of_vote ? talk_vote : talk_auction)(text());
    tell_events();
}

static void voices(void)
{
    printf("[%s,[", questinfo ? "true" : "false");
    for (int c = 0; c < characters; c++) {
        struct obj_data *paper = 0;
        for (int i = 0; who[c]->desc && i < items; i++)
            if (who[c]->desc->sstr == &what[i]->action_description) paper = what[i];
        printf(c ? ",[%d,%d,%d]" : "[%d,%d,%d]", who[c]->channels, GET_MANA(who[c]), item(paper));
    }
    printf("]]\n");
}

/* The kind with this number: 0 is that of all other things, and each board has the next one. */
static void is_board(void)
{
    struct obj_data *obj = what[number()];
    int virt = number(), kind = 1;
    while (obj_index[kind].virt && obj_index[kind].virt != virt) kind++;
    obj_index[kind].virt = virt;
    obj_index[kind].func = board;
    obj->item_number = kind;
}

static void use_board(void)
{
    int command = number();
    struct char_data *ch = who[number()];
    if (board(0, ch, command, text(), SPEC_CMD)) new_event("takes", "");
    tell_events();
}

static void posts(void)
{
    struct char_data *ch = who[number()];
    if (!ch->desc || !is_for_a_board(ch->desc->str)) {
        fprintf(stderr, "they write on no board\n");
        exit(2);
    }
    *ch->desc->str = strdup(text());
    end_text(ch->desc);
    tell_events();
}

static bool obey(char *kind)
{
    if (!strcmp(kind, "act")) do_act();
    else if (!strcmp(kind, "come")) come();
    else if (!strcmp(kind, "magic")) magic();
    else if (!strcmp(kind, "company")) company();
    else if (!strcmp(kind, "charm")) {
        company_charm();
        tell_events();
    }
    else if (!strcmp(kind, "wears_off")) wears_off();
    else if (!strcmp(kind, "part")) {
        struct char_data *ch = who[number()];
        if (ch->master) stop_follower(ch);
        stop_all_followers(ch);
        tell_events();
    }
    else if (!strcmp(kind, "gone")) gone();
    else if (!strcmp(kind, "casts")) casts();
    else if (!strcmp(kind, "pulses")) pulses(number());
    else if (!strcmp(kind, "later")) {
        clock_now += number();
        pulses(1);
    }
    else if (!strcmp(kind, "grounds")) grounds();
    else if (!strcmp(kind, "indoors")) {
        indoors();
        puts("done");
    }
    else if (!strcmp(kind, "held")) printf("%zu\n", bytes_held());
    else if (!strcmp(kind, "announce")) announce();
    else if (!strcmp(kind, "voices")) voices();
    else if (!strcmp(kind, "send")) do_send();
    else if (!strcmp(kind, "colored")) do_colored();
    else if (!strcmp(kind, "fits")) fits();
    else if (!strcmp(kind, "do")) do_command();
    else if (!strcmp(kind, "board")) use_board();
    else if (!strcmp(kind, "posts")) posts();
    else if (!strcmp(kind, "saves")) {
        if (chdir(word())) exit(2);
        boot_players(PLAYER_DIR, READ_PLAYER);
        tell_events();
    }
    else if (!strcmp(kind, "shelf")) {
        if (chdir(word())) exit(2);
        puts("done");
    } else if (!strcmp(kind, "is_board")) {
        is_board();
        puts("done");
    }
    else if (!strcmp(kind, "next")) {
        struct descriptor_data *d = who[number()]->desc;
        if (d->showstr_point) show_string(d, "");
        tell_events();
    }
    else if (!strcmp(kind, "grow")) {
        extern void GrowPlants(int);
        GrowPlants(0);
        tell_events();
    }
    else if (!strcmp(kind, "deeds")) read_deeds();
    else if (!strcmp(kind, "titles")) put_titles();
    else if (!strcmp(kind, "texts")) read_texts();
    else if (!strcmp(kind, "sky")) {
        time_info.hours = number();
        time_info.day = number();
        time_info.month = number();
        weather_info.sky = number();
        weather_info.change = number();
        puts("done");
    }
    else if (!strcmp(kind, "seed")) {
        srandom(number());
        puts("done");
    }
    else if (!strcmp(kind, "connect")) {
        connect();
        puts("done");
    } else if (!strcmp(kind, "follow")) {
        company_follow();
        puts("done");
    } else if (!strcmp(kind, "blocks")) {
        struct char_data *ch = who[number()];
        ch->channels = number();
        puts("done");
    } else if (!strcmp(kind, "guild")) {
        guild();
        puts("done");
    } else if (!strcmp(kind, "closes")) {
        guilds[number()].guildflags = 0;
        puts("done");
    } else if (!strcmp(kind, "duels")) {
        duels();
    } else if (!strcmp(kind, "quests")) {
        questinfo = number();
        puts("done");
    }
    else
        return shops_obey(kind, tell_events) || bank_obey(kind, tell_events) ||
               keeps_obey(kind, tell_events) || things_obey(kind, tell_events) ||
               guilds_obey(kind, tell_events) || mail_obey(kind, tell_events) ||
               rent_obey(kind, tell_events) || counters_obey(kind, tell_events) ||
               hero_obey(kind, tell_events) || stat_obey(kind);
    return true;
}

int main(void)
{
    assign_command_pointers();
    assign_spell_pointers();
    land_forget = forget;
    event_init();
    assign_max_race_attributes();
    return land_serve(obey);
}

/* A missing workpiece or loan is reported in make_object itself, before
 * the caller can tell anybody what went wrong. Hear that line too. */
#define ban_list_element ban_list_element_for_objects
#define special_affect_type special_affect_type_for_objects
#define specialaffects specialaffects_for_objects
#define attack_hit_type attack_hit_type_for_objects
/* With a god listening, observe the real message on their connection.
 * Otherwise record it here, as for the other calls in spec_rooms.c. */
static void object_report(const char *text)
{
    int before = events;
    log_msg(text);
    if (events == before) logged(text);
}
#define log_msg object_report
#include "db.object.c"
#undef log_msg
#undef attack_hit_type
#undef specialaffects
#undef special_affect_type
#undef ban_list_element
