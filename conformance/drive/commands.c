/* What the server makes of a line, without the rest of the game: this program is linked with
 * the server's own objects (compile::driver) and decides nothing about commands itself. It has
 * two rooms, one character, and as many others as it is told to have, with real programs, which
 * the server's own reader reads, and special procedures, which are functions of this program.
 * The handlers of all commands but chpwd are functions of this program too, which only say that
 * they ran; vprint then has the rest of its line interpreted, as it does in the game.
 *
 *   commands FOLDER      an empty folder, for the files with the programs
 *
 * Its input is a request on each line. Bytes are in hexadecimal, and "-" is none.
 *
 *   find WORD            answers with the place in the table of what lookup_command finds
 *   typed READ...        somebody on a new connection sends this, in so many reads: a line of
 *                        input ("line"), and what they are told at once ("now") or later
 *                        ("later"), in process_input's own order within each read
 *   new                  start again: the character stands in the first room, a player whom
 *                        somebody is connected to, and nobody else is there
 *   set WHAT VALUE...    change the character, as set() below has it
 *   alias WORD LINE      give them one more
 *   owner N HOLDER WHERE HEAD RETURNS THEN SPECIAL THEN
 *                        a room, monster or item: WHERE is the room, or the place where it is
 *                        worn. It has a program with the arguments HEAD, which says so to the
 *                        room, does the statement THEN (bytes), which can be about the monster
 *                        itself ("me"), and returns RETURNS; and a
 *                        special procedure that does THEN (WHAT=VALUE, with set()) and
 *                        returns SPECIAL.
 *   do LINE              they type it (typed_line). Answers with what happened, a line for each:
 *                          text BYTES                      what the character and an onlooker
 *                                                          read since the last line
 *                          special N NUMBER ARGUMENT       owner N was asked
 *                          run PLACE NUMBER ARGUMENT       a handler, by its place in the table
 *                          log BYTES, recent BYTES         what the two logs got, at the end
 *                          end POSITION ROOM FLAGS AFFECTED EDITING
 *                                                          what the character is like then
 *
 *   has LINE             somebody else has them do it (command_interpreter). The same answers.
 *
 * Every answer ends with an empty line. */

#include <string>

#define main server_main
#include "main.c"
#undef main

#include <ctype.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/stat.h>

#include "cmdtab.h"
#include "act.h"
#include "handler.h"
#include "interpreter.h"
#include "mobprog2.h"
#include "ringlog.h"
#include "spec.h"
#include "spells.h"
#include "utility.h"
#include "varfunc.h"

extern struct fedit_data fedit;
extern struct room_data *room_db[];
extern struct index_data *mob_index, *obj_index;
extern int top_of_mobt, top_of_objt;
extern struct zone_data *zone_table;
extern struct ring { int next; char lines[4097]; } RingLog; /* ringlog.c */
int process_input(struct descriptor_data *t);
int get_from_q(struct txt_q *queue, char *dest, int max);
void clear_aliases(struct char_data *ch);
void ReadSingleMobprog(char *, long, int, int, char);
void ReadSingleObjprog(char *, long, int, int, char);
void ReadSingleRoomprog(char *, long, int, int, char);

enum { OWNERS = 16, ROOMS = 2, FIRST_ROOM = 3001, VPRINT = 531 };

/* ---- Bytes ---- */

static void put(const char *bytes)
{
    if (!*bytes) putchar('-');
    for (; *bytes; bytes++) printf("%02x", (unsigned char)*bytes);
}

/* The bytes that a word of the input stands for. Each call has memory of its own. */
static char *bytes(const char *hex)
{
    char *result = (char *)calloc(strlen(hex) / 2 + 2, 1);
    unsigned int byte;
    for (int i = 0; sscanf(hex + 2 * i, "%2x", &byte) == 1; i++) {
        result[i] = byte;
        if (!hex[2 * i + 2]) break;
    }
    return result;
}

static char *word(void) { return strtok(0, " \n"); }
static long number_word(void) { return atol(word()); }

/* ---- What is there ---- */

static struct descriptor_data connection;
static struct char_data hero, behind, onlooker[ROOMS];
static struct room_data rooms[ROOMS];
static struct affected_type chameleon;

static struct {
    void *thing;         /* the room, monster or item */
    int special;         /* -1: it has none */
    char then[64];
} owners[OWNERS];
static struct char_data monsters[OWNERS];
static struct obj_data items[OWNERS];
static int count, aliases;

/* What the character and those in the room were told since the last time. */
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
}

static void set(const char *what, long value)
{
    struct char_data *real = hero.orig ? hero.orig : &hero;
    if (!strcmp(what, "no_specials")) no_specials = value;
    else if (!strcmp(what, "frozen")) hero.freeze = value;
    else if (!strcmp(what, "connected")) hero.desc = value ? &connection : 0;
    else if (!strcmp(what, "monster")) {
        /* 0 a player, 1 a monster, 2 a player in the shape of one */
        hero.specials.mob_act = value == 0 ? 0 : value == 1 ? ACT_ISNPC : ACT_ISNPC | ACT_POLYSELF;
    }
    else if (!strcmp(what, "room")) {
        char_from_room(&hero);
        if (value >= 0) char_to_room(&hero, FIRST_ROOM + value);
        else hero.in_room = NOWHERE;
    }
    /* PLR_* and AFF_*, as a program sets them */
    else if (!strcmp(what, "flags")) hero.specials.flags = value;
    else if (!strcmp(what, "affected")) AFF_FLAGS(&hero) = value;
    else if (!strcmp(what, "chameleon")) hero.affected = value ? &chameleon : 0;
    else if (!strcmp(what, "position")) GET_POS(&hero) = value;
    else if (!strcmp(what, "trust")) hero.player.trust = value;
    /* somebody else is behind the character */
    else if (!strcmp(what, "behind")) hero.orig = value ? &behind : 0;
    else if (!strcmp(what, "real_trust")) real->player.trust = value;
    else if (!strcmp(what, "level")) real->player.maxlevel = value;
    else if (!strcmp(what, "groups")) GCMD_FLAGS(real) = value;
    else if (!strcmp(what, "editing")) fedit.ch = value ? &hero : 0;
    else {
        fprintf(stdout, "no such thing: %s\n", what);
        exit(1);
    }
}

static int asked(void *me, struct char_data *ch, int cmd, char *argument, int type)
{
    char then[64], *value;
    int n;
    for (n = 0; owners[n].thing != me; n++)
        ;
    told();
    printf("special %d %d ", n, cmd);
    put(argument);
    printf(ch == &hero && type == SPEC_CMD ? "\n" : " of somebody else\n");
    strcpy(then, owners[n].then);
    if ((value = strchr(then, '='))) {
        *value++ = 0;
        set(then, atol(value));
    }
    return owners[n].special;
}

/* ---- The handlers: entry N of the table and those before it ---- */

template <int N> struct Entry {
    static void ran(struct char_data *ch, char *argument, int number)
    {
        told();
        printf("run %d %d ", N, number);
        put(argument);
        printf(ch == &hero ? "\n" : " for somebody else\n");
        /* which is what vprint and at do with the rest of their line */
        if (cmd_list[N].index == VPRINT) line_goes_on(ch, argument, 1);
    }
    static void take_over(int entries)
    {
        /* The server knows a line with a password by this handler, which is thus the real one. */
        if (N < entries && cmd_list[N].command_pointer && cmd_list[N].command_pointer != do_passwd)
            cmd_list[N].command_pointer = ran;
        Entry<N - 1>::take_over(entries);
    }
};
template <> struct Entry<-1> {
    static void take_over(int) {}
};

/* ---- The requests ---- */

static void begin_again(void)
{
    for (int i = 0; i < ROOMS; i++) {
        rooms[i].people = 0;
        rooms[i].contents = 0;
        rooms[i].funct = 0;
        rooms[i].roomprogs2 = 0;
        clear_char(&onlooker[i]);
        onlooker[i].desc = &connection;
        onlooker[i].player.trust = TRUST_IMP; /* sees everybody */
        char_to_room(&onlooker[i], FIRST_ROOM + i);
    }
    clear_char(&hero);
    clear_char(&behind);
    hero.player.short_descr = ss_make("Shape");
    hero.player.name = ss_make("Hero");
    hero.player.sex = SEX_NEUTRAL;
    GET_HIT(&hero) = 1; /* whoever has none cannot stand beside a mount */
    behind.player.name = ss_make("Behind");
    hero.desc = &connection;
    connection.character = &hero;
    clear_aliases(&hero);
    char_to_room(&hero, FIRST_ROOM);
    fedit.ch = 0;
    for (int i = 0; i <= OWNERS; i++) {
        mob_index[i].func = obj_index[i].func = 0;
        mob_index[i].mobprogs2 = obj_index[i].objprogs2 = 0;
    }
    no_specials = 0;
    count = aliases = 0;
}

static void alias(void)
{
    hero.aliases->pattern[aliases] = bytes(word());
    hero.aliases->alias[aliases++] = bytes(word());
}

/* Those of a list stay in the order in which they come. */
static struct obj_data **end_of(struct obj_data **list)
{
    while (*list) list = &(*list)->next_content;
    return list;
}

static void owner(void)
{
    char name[32], path[64];
    int n = number_word();
    char *holder = word();
    int where = number_word();
    char *head = word(), *returns = word(), *then = word();
    struct char_data **last;

    if (n != count++ || n >= OWNERS) exit(2);
    owners[n].special = number_word();
    strcpy(owners[n].then, word());

    /* Number 0 of both kinds is nobody: a player has it, too. */
    const char *kind = !strcmp(holder, "room") ? "room" : !strcmp(holder, "monster") ? "mob" : "obj";
    if (*kind == 'r') {
        owners[n].thing = &rooms[where];
        if (owners[n].special >= 0) rooms[where].funct = asked;
    } else if (*kind == 'm') {
        struct char_data *monster = &monsters[n];
        clear_char(monster);
        monster->nr = n + 1;
        monster->specials.mob_act = ACT_ISNPC | ACT_SPEC;
        monster->player.short_descr = monster->player.name = ss_make("a monster");
        monster->in_room = FIRST_ROOM + where;
        for (last = &rooms[where].people; *last; last = &(*last)->next_in_room)
            ;
        *last = monster;
        owners[n].thing = monster;
        if (owners[n].special >= 0) mob_index[n + 1].func = asked;
    } else {
        struct obj_data *item = &items[n];
        memset(item, 0, sizeof *item);
        item->item_number = n + 1;
        if (!strcmp(holder, "floor")) *end_of(&rooms[where].contents) = item;
        else if (!strcmp(holder, "carried")) *end_of(&hero.carrying) = item;
        else hero.equipment[where] = item;
        owners[n].thing = item;
        if (owners[n].special >= 0) obj_index[n + 1].func = asked;
    }
    if (strcmp(head, "-")) {
        snprintf(name, sizeof name, "p%d", n);
        snprintf(path, sizeof path, "../lib/progs/%sprogs/%s.prg", kind, name);
        FILE *file = fopen(path, "w");
        fprintf(file,
                ">command_prog(%s, ch=$n, arg=$a, cmd=$s, m=$m%s) {\n"
                "  SendToRoomExcept(\"program %d \" + m + \"|\" + cmd + \"|\" + arg,"
                " GetInRoom(ch), ch)\n"
                "  %s\n  return %s\n}\n",
                bytes(head), *kind == 'm' ? ", me=$t" : "", n, strcmp(then, "-") ? bytes(then) : "",
                strcmp(returns, "-") ? bytes(returns) : "");
        fclose(file);
        if (*kind == 'r') ReadSingleRoomprog(name, FIRST_ROOM + where, 0, 0, 0);
        else if (*kind == 'm') ReadSingleMobprog(name, n + 1, 0, 0, 0);
        else ReadSingleObjprog(name, n + 1, 0, 0, 0);
    }
}

/* The lines of the server's log that say what somebody typed: not the time before them. */
static void logged(char *log)
{
    for (char *line = strtok(log, "\n"); line; line = strtok(0, "\n")) {
        char *text = strstr(line, " :: ");
        if (text && !strncmp(text + 4, hero.orig ? "Behind:" : "Hero:", hero.orig ? 7 : 5)) {
            printf("log ");
            put(text + 4);
            putchar('\n');
        }
    }
}

/* The crash report prints both parts of the ring, oldest first. Player input
   may contain either marker, so check only the two ends of this dump. */
static void dump_recent(void)
{
    static const char first[] = ">>>>> Dumping Ring Log <<<<<\n";
    static const char last[] = ">>>>> End of Ring Log <<<<<\n";
    const size_t head = sizeof first - 1, tail = sizeof last - 1;
    char *dump = 0;
    size_t size = 0;
    FILE *was = stderr;
    FILE *out = open_memstream(&dump, &size);
    if (!out) {
        perror("open_memstream");
        exit(1);
    }
    stderr = out;
    rl_dump();
    stderr = was;
    if (fclose(out) || size < head + tail ||
        memcmp(dump, first, head) || memcmp(dump + size - tail, last, tail)) {
        fprintf(stderr, "incomplete ring log dump\n");
        exit(1);
    }
    dump[size - tail] = 0;
    put(dump + head);
    free(dump);
}

static void interpret(bool typed)
{
    char *line = bytes(word()), *log = 0, *text = (char *)malloc(MAX_STRING_LENGTH);
    size_t size;
    FILE *was = stderr;

    strcpy(text, line);
    memset(&RingLog, 0, sizeof RingLog);
    fflush(was);
    stderr = open_memstream(&log, &size);
    if (typed)
        typed_line(&hero, text);
    else
        command_interpreter(&hero, text, 1);
    fclose(stderr);
    stderr = was;

    told();
    logged(log);
    printf("recent ");
    dump_recent();
    printf("\nend %d %ld %lu %lu %d\n", GET_POS(&hero),
           hero.in_room == NOWHERE ? -1 : (long)hero.in_room - FIRST_ROOM, hero.specials.flags,
           AFF_FLAGS(&hero), fedit.ch == &hero);
    free(log);
    free(text);
    free(line);
}

static void drain(const char *kind, struct txt_q *queue)
{
    char text[MAX_STRING_LENGTH];
    while (get_from_q(queue, text, sizeof text)) {
        printf("%s ", kind);
        put(text);
        putchar('\n');
    }
}

/* Only process_input chooses how much to read this turn. A new batch
   follows whatever it left, including raw zeros. Feeding a nonblocking
   socket in one write would instead depend on the host's queue size. */
static std::string typed_bytes;
static int typed_descriptor = -1;

static ssize_t typed_read(int fd, void *target, size_t room)
{
    if (fd != typed_descriptor) return ::read(fd, target, room);
    if (typed_bytes.empty()) {
        errno = EWOULDBLOCK;
        return -1;
    }
    size_t n = typed_bytes.copy((char *)target, room);
    typed_bytes.erase(0, n);
    return n;
}

static void typed(void)
{
    static struct descriptor_data typist;
    int ends[2];
    char *read, now[4 * MAX_STRING_LENGTH];
    ssize_t n;

    if (socketpair(AF_UNIX, SOCK_STREAM, 0, ends)) exit(3);
    if (fcntl(ends[0], F_SETFL, O_NONBLOCK) < 0 ||
        fcntl(ends[1], F_SETFL, O_NONBLOCK) < 0) exit(3);
    typed_descriptor = ends[0];
    memset(&typist, 0, sizeof typist);
    typist.descriptor = ends[0];
    while ((read = word())) {
        size_t length = strcmp(read, "-") ? strlen(read) / 2 : 0;
        char *sent = bytes(read);
        typed_bytes.append(sent, length);
        free(sent);
        if (process_input(&typist) < 0) exit(4);
        for (;;) {
            n = ::read(ends[1], now, sizeof now - 1);
            if (n < 0 && errno == EINTR) continue;
            if (n < 0 && (errno == EWOULDBLOCK || errno == EAGAIN)) break;
            if (n <= 0) exit(4);
            now[n] = 0;
            printf("now ");
            put(now);
            putchar('\n');
        }
        drain("later", &typist.output);
        drain("line", &typist.input);
        printf("read\n");
    }
    typed_bytes.clear();
    typed_descriptor = -1;
    close(ends[0]);
    close(ends[1]);
}

int main(int argc, char **argv)
{
    char *request = 0;
    size_t size = 0;
    int entries = 0;

    if (argc != 2 || chdir(argv[1])) return 2;
    mkdir("lib", 0700);
    mkdir("lib/progs", 0700);
    mkdir("lib/progs/mobprogs", 0700);
    mkdir("lib/progs/objprogs", 0700);
    mkdir("lib/progs/roomprogs", 0700);
    mkdir("src", 0700);
    if (chdir("src")) return 2;

    assign_command_pointers();
    while (cmd_list[entries].name) entries++;
    if (entries > 700) return 2;
    Entry<699>::take_over(entries);
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    CREATE(mob_index, struct index_data, OWNERS + 1);
    CREATE(obj_index, struct index_data, OWNERS + 1);
    top_of_mobt = top_of_objt = OWNERS;
    CREATE(zone_table, struct zone_data, 1);
    for (int i = 0; i <= OWNERS; i++) mob_index[i].virt = obj_index[i].virt = i;
    for (int i = 0; i < ROOMS; i++) {
        rooms[i].number = FIRST_ROOM + i;
        room_db[FIRST_ROOM + i] = &rooms[i];
    }
    top_of_world = FIRST_ROOM + ROOMS;
    chameleon.type = SKILL_CHAMELEON;
    begin_again();

    while (getline(&request, &size, stdin) > 0) {
        char *kind = strtok(request, " \n");
        if (!strcmp(kind, "find")) {
            char *name = bytes(word());
            struct command_info *found = lookup_command(name, 0);
            printf("%ld\n", found ? (long)(found - cmd_list) : -1);
            free(name);
        } else if (!strcmp(kind, "typed")) typed();
        else if (!strcmp(kind, "new")) begin_again();
        else if (!strcmp(kind, "set")) {
            char *what = word();
            set(what, number_word());
        } else if (!strcmp(kind, "alias")) alias();
        else if (!strcmp(kind, "owner")) owner();
        else if (!strcmp(kind, "do")) interpret(true);
        else if (!strcmp(kind, "has")) interpret(false);
        else return 5;
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}

/* Compile the original reader here, just as telling.c takes comm.c.
   The server's inet.h and unguarded end of db.h repeat declarations. */
#define inet_addr commands_inet_addr
#define inet_network commands_inet_network
#define inet_makeaddr commands_inet_makeaddr
#define inet_lnaof commands_inet_lnaof
#define inet_netof commands_inet_netof
#define ban_list_element commands_ban_list_element
#define special_affect_type commands_special_affect_type
#define specialaffects commands_specialaffects
#define read(...) typed_read(__VA_ARGS__)
#include "comm.c"
#undef read
