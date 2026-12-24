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
 *   come HOW C ROOM              C comes into the room: "alone" with char_to_room, or with do_move
 *                                ("walk", with their mount if they have one), do_goto ("goto") or
 *                                RawSummon ("summon"), by the last character, who has to be there
 *   mount C MOUNT
 *   magic                        [the AFF_* of everybody], [the five effects of every item]
 *
 * All but `mount` answer with a line of JSON: what everybody read and what else happened, in order,
 * or the text. Of what happens when somebody comes, only what is told of magic that fades. The
 * others answer "done". A monster of kind 1 has a program that notices what is done. */

#define main server_main
#include "main.c"
#undef main

#include "act.h"
#include "magicutils.h"
#include "proto.h"
#include "land.h"

int RawMove(struct char_data *ch, int dir);

enum { MOST_EVENTS = 8192 };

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

/* ---- What happened ---- */

/* The queues are empty after it. */
static void find_who_reads(void)
{
    for (int c = 0; c < connections; c++) {
        struct txt_q *queue = &connection[c]->output;
        for (struct txt_block *block = queue->head; block; block = block->next)
            for (int i = 0; i < events; i++)
                if (happened[i].text == block->text) happened[i].who = connection[c]->character;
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

static void forget(void)
{
    list_init(&descriptor_list, 0);
    connections = events = 0;
    MOBTrigger = TRUE;
    mob_index[1].progtypes = ACT_PROG;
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
    else if (!strcmp(how, "room")) send_to_room(line, FIRST_ROOM + a);
    else if (!strcmp(how, "room_formatted")) send_to_room_formatted(line, FIRST_ROOM + a);
    else if (!strcmp(how, "room_except")) send_to_room_except(line, FIRST_ROOM + a, who[b]);
    else if (!strcmp(how, "room_except_formatted"))
        send_to_room_except_formatted(line, FIRST_ROOM + a, who[b]);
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
    long room = FIRST_ROOM + number();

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
    for (int c = 0; c < characters; c++) printf(c ? ",%lu" : "%lu", AFF_FLAGS(who[c]));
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

static bool obey(char *kind)
{
    if (!strcmp(kind, "act")) do_act();
    else if (!strcmp(kind, "come")) come();
    else if (!strcmp(kind, "magic")) magic();
    else if (!strcmp(kind, "send")) do_send();
    else if (!strcmp(kind, "colored")) do_colored();
    else if (!strcmp(kind, "connect")) {
        connect();
        puts("done");
    } else if (!strcmp(kind, "mount")) {
        struct char_data *ch = who[number()], *mount = who[number()];
        MOUNTED(ch) = mount;
        RIDDEN(mount) = ch;
        puts("done");
    }
    else return false;
    return true;
}

int main(void)
{
    land_forget = forget;
    return land_serve(obey);
}
