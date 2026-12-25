/* The guilds in a small land. telling.c, which has land.h and guilds.c, hands what nobody else knows to
 * guilds_obey().
 *
 *   founded DIR            the game has guilds from here on: bootguilds(), with guilds.dat and guilds.log
 *                          in DIR, where they are also written. What it says
 *   role C FLAGS           what C is in their guild: 1 the master, 2 an assistant, 0 any member
 *   kept                   guilds.dat is written: write_guilds()
 *   noted NAME DEED AMOUNT N  NAME has done this in guild N, and guilds.log is written: glog()
 *   vault C COMMAND TEXT   C types the command with this number and TEXT after it in the bank of the
 *                          guilds: what happens. `served` says whether the bank took it
 *   of_guilds              [for each guild from 1 on [its GUILD_*, name, description, gold, experience],
 *                          for each character the number and the flags that their save would have, and
 *                          their experience] */

static void founded(void)
{
    if (chdir(word())) exit(2);
    bootguilds();
}

static void of_guilds(void)
{
    printf("[[");
    for (int n = 1; n < MAXGUILDS; n++) {
        printf(n > 1 ? ",[%d," : "[%d,", guilds[n].guildflags);
        put_text(guilds[n].guildname);
        putchar(',');
        put_text(guilds[n].guilddesc);
        printf(",%lld,%lld]", guilds[n].guildgold, guilds[n].guildexp);
    }
    printf("],[");
    for (int c = 0; c < characters; c++)
        printf(c ? ",[%d,%d,%lld]" : "[%d,%d,%lld]", who[c]->player.guildinfo.guildnumber,
               who[c]->player.guildinfo.guildflags, GET_EXP(who[c]));
    printf("]]\n");
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool guilds_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "founded")) {
        founded();
        tell();
    } else if (!strcmp(kind, "role")) {
        struct char_data *ch = who[number()];
        ch->player.guildinfo.setflag(number());
        puts("done");
    } else if (!strcmp(kind, "kept")) {
        write_guilds();
        puts("done");
    } else if (!strcmp(kind, "noted")) {
        char *name = word();
        int deed = number(), amount = number();
        glog(name, deed, amount, number());
        puts("done");
    } else if (!strcmp(kind, "vault")) {
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        served = guild_bank(0, ch, command, argument, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "of_guilds")) of_guilds();
    else return false;
    return true;
}
