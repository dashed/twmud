/* The shipped WHO daemon, at startup. No listening, connections, file
 * descriptors, machine clock or name service. A single word selects the
 * first arrival. A bar separates consecutive passes through the loop. */

#include <netdb.h>
#include <netinet/in.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#define main unused_server_main
#include "main.c"
#undef main
#include "multiclass.h"
#include "util_str.h"

enum { GAME_DOOR = 6, DOOR = 7, VISITOR = 8 };
static int poll_turn;
static char which[20];

static int opens(int number)
{
    printf("open %d;", number);
    return number == 1025 ? GAME_DOOR : DOOR;
}

static int waiting(fd_set *in)
{
    if (!FD_ISSET(DOOR, in)) abort();
    printf("poll;");
    if (poll_turn || strcmp(which, "idle")) return 1;
    FD_ZERO(in);
    return 0;
}

static int arrives(int here, struct sockaddr *from)
{
    if (here != DOOR) abort();
    printf("accept;");
    if (!poll_turn && !strcmp(which, "retry")) return -1;
    const unsigned char address[] = {192, 0, 2, 17};
    struct sockaddr_in *peer = (struct sockaddr_in *)from;
    memcpy(&peer->sin_addr, address, sizeof(address));
    return VISITOR;
}

static struct hostent *lookup(void)
{
    static char name[] = "caller.example";
    static struct hostent answer;
    answer.h_name = name;
    printf("ask;");
    return &answer;
}

static int sends(int to, const char *text, int count)
{
    if (to != VISITOR) abort();
    for (int i = 0; i < count; ++i) {
        if (text[i] == '\n') printf("\\n");
        else if (text[i] == '\r') printf("\\r");
        else putchar(text[i]);
    }
    return count;
}

static void closes(int what)
{
    if (what == VISITOR) printf("hang up;");
    else if (what == DOOR) printf("close;");
    else abort();
}

#define init_socket(number) opens(number)
#define log_msg(text) printf("log %s;", text)
#define select(n, in, out, gone, timeout) waiting(in)
#define getsockname(fd, address, length) ((void)0)
#define accept(fd, from, length) arrives(fd, from)
#define gethostbyaddr(address, length, kind) lookup()
#define perror(text) ((void)0)
#define write(fd, text, length) sends(fd, text, length)
#define time(out) ((time_t)(100 + poll_turn / 3))
#define close(fd) closes(fd)
/* These declarations in db.h lie outside its include guard. */
#define ban_list_element ban_list_element_again
#define special_affect_type special_affect_type_again
#define specialaffects specialaffects_again
#include "whod.c"
#undef specialaffects
#undef special_affect_type
#undef ban_list_element

/* Normally the first poll comes before any game connections. After a
 * failed accept it is possible to reach another poll. Nobody here has a
 * name or a title. None is requested in the mode of the shipped game. */
static void crowd(void)
{
    static struct char_data people[8];
    static struct descriptor_data linked[7];
    static char *draft;
    for (int i = 0; i < 7; ++i) people[i].desc = &linked[i];
    linked[0].str = &draft;
    people[1].player.trust = TRUST_GRUNT;
    people[2].player.trust = TRUST_GRUNT;
    people[2].specials.flags = PLR_NOWIZ;
    people[3].invis_level = 1;
    people[4].specials.mob_act = ACT_ISNPC;
    people[5].player.trust = TRUST_LORD;
    people[5].specials.flags = PLR_NOWIZ;
    people[6].player.trust = TRUST_GRUNT;
    people[6].invis_level = 1;
    for (int i = 0; i < 8; ++i) array_insert(&character_list, &people[i]);
}

int main(void)
{
    if (scanf("%19s", which) != 1) return 2;
    list_init(&descriptor_list, 0);
    array_init(&character_list, 8, 1);
    init_whod(1025);
    opens(1025); /* The ordinary opening in run_the_game, after init_whod. */
    for (poll_turn = 0; poll_turn < 8 && strcmp(which, "end"); ++poll_turn) {
        if (poll_turn == 1 && !strcmp(which, "retry")) {
            crowd();
            slownames = 0;
        }
        putchar('|');
        whod_loop();
    }
    close_whod();
    close_whod();
    putchar('\n');
    return 0;
}
