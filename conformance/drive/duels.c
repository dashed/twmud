/* Who may attack whom in the C++ server: this program is linked with the server's own objects
 * (compile::driver). It reads a request from each line: those of land.h, and
 *
 *   follow C LEADER    as in company.h
 *   set N              what the gods have set for all players: PKILLABLE
 *   guild N 0|1        whether there is a guild with this number
 *   team C N           a program has given C the variable "ctf_team"
 *   colour C TEXT      the same, with a colour or the empty text
 *   team_of C KIND N   the same, by reference to a character, item or room
 *   remove R           remove an empty room after the teams are set
 *   may C              the answer has a 1 for everybody whom C may attack, and a 0 for all others:
 *                      can_pkill
 *
 * All others answer "done". */

#define main server_main
#include "main.c"
#undef main

#include "guilds.h"
#include "varfunc.h"
#include "land.h"
#include "company.h"
#include "team.h"

extern struct Guild guilds[];
int can_pkill(struct char_data *ch, struct char_data *victim);

static bool happens(char *kind)
{
    if (!strcmp(kind, "follow")) company_follow();
    else if (!strcmp(kind, "set")) PKILLABLE = number();
    else if (!strcmp(kind, "guild")) {
        long n = number();
        guilds[n].guildflags = number() ? GUILD_ACTIVE : GUILD_EMPTY;
    } else if (!strcmp(kind, "team") || !strcmp(kind, "colour")) {
        struct char_data *ch = who[number()];
        Variable *team = team_variable(ch);
        if (!strcmp(kind, "colour")) team->SetData(text());
        else team->SetData(number());
    } else if (!strcmp(kind, "team_of")) {
        Variable *team = team_variable(who[number()]);
        char *type = word();
        int id = number();
        if (!strcmp(type, "character")) team->SetData(who[id]);
        else if (!strcmp(type, "item")) team->SetData(what[id]);
        else if (!strcmp(type, "room")) team->SetData(room_db[first_room + id]);
        else return false;
    } else if (!strcmp(kind, "remove")) {
        int room = first_room + number();
        room_remove(room);
        if (room_db[room]) return false;
    } else return false;
    printf("done\n");
    return true;
}

static bool obey(char *kind)
{
    if (strcmp(kind, "may")) return happens(kind);
    struct char_data *ch = who[number()];
    for (int c = 0; c < characters; c++) putchar(can_pkill(ch, who[c]) ? '1' : '0');
    putchar('\n');
    return true;
}

int main(void) { return land_serve(obey); }
