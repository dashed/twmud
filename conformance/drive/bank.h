/* The bank in a small land. telling.c, which has land.h and writes down what happens, hands what
 * neither it nor shops.h knows to bank_obey().
 *
 *   hears C                the god C reads what the log says from here on. A land has no hall of the
 *                          guard, and the log says so when a hunter should come
 *   banks C COMMAND TEXT   C types the command with this number and TEXT after it in the bank: what
 *                          happens. Whoever is saved has an event "save"
 *   served                 whether the bank took the last one: 0 or 1
 *   purses                 for each character the coins in their hand and in the bank */

static int served;

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool bank_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "hears")) {
        struct char_data *ch = who[number()];
        SET_BIT(GCMD_FLAGS(ch), GCMD_GEN);
        ch->log_flags = ~0;
        puts("done");
    } else if (!strcmp(kind, "banks")) {
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        served = bank(0, ch, command, argument, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "served")) printf("%d\n", served);
    else if (!strcmp(kind, "purses")) {
        for (int c = 0; c < characters; c++)
            printf("%s[%d,%d]", c ? "," : "[", GET_GOLD(who[c]), GET_BANK(who[c]));
        puts("]");
    } else return false;
    return true;
}
