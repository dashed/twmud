/* What a save does to somebody who plays on, for a driver that writes no file of a player.
 *
 * The server takes off what they wear, ends what lasts on them, writes, and puts both back. So each flag
 * of these is set again, also one that something has taken from them meanwhile. For somebody in a shape
 * SwitchStuff does the same, with the body that has all of it. Of a god in a monster it is the god who is
 * saved, and the monster has what it had. */
static void are_written(struct char_data *ch)
{
    if (!IS_PC(ch) && ch->orig) ch = ch->orig;
    static FILE *nobody_reads = fopen("/dev/null", "w");
    int hit = GET_HIT(ch), mana = GET_MANA(ch), move = GET_MOVE(ch);
    if (!nobody_reads || write_player(ch, nobody_reads, 0, 0)) exit(5);
    GET_HIT(ch) = hit;
    GET_MANA(ch) = mana;
    GET_MOVE(ch) = move;
}
