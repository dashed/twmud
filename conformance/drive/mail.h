/* Letters in a small land. telling.c, which has land.h and writes down what happens, hands what
 * neither it nor the headers before this one know to mail_obey(). Who can be saved is "disk" of things.h.
 *
 *   saved_as NAME          there is a save of a player with this name, who is not in the game
 *   mails WHAT C TEXT      C types one of the commands for letters and TEXT after it: "post", "receive"
 *                          or "check". "comes" is the look for letters when they come into the game.
 *                          What happens. The files are in the folder of `shelf`. What each has is
 *                          "wares" of shops.h */

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool mail_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "saved_as")) {
        if (saved_names == MOST) abort();
        snprintf(saved_name[saved_names++], sizeof *saved_name, "%s", text());
        puts("done");
    } else if (!strcmp(kind, "refusal_at")) {
        refusal_at = number();
        puts("done");
    } else if (!strcmp(kind, "post_report")) {
        post_report = number();
        puts("done");
    } else if (!strcmp(kind, "mails")) {
        char *what = word();
        struct char_data *ch = who[number()];
        char *argument = text();
        if (!strcmp(what, "post")) do_mail_send(ch, argument, CMD_SEND);
        else if (!strcmp(what, "receive")) do_mail_receive(ch, argument, CMD_RECEIVE);
        else do_mail_check(ch, argument, strcmp(what, "comes") ? CMD_CHECK : 0);
        tell();
    } else return false;
    return true;
}
