/* An inn in a small land. telling.c, which has land.h and writes down what happens, hands what neither
 * it nor shops.h nor bank.h knows to rent_obey(). It includes recept.c itself, which is left out of the
 * objects of the server then.
 *
 *   inn R                  the monster R is a receptionist, and nothing is up for auction
 *   auctions WHAT C        C "sells" what is up for auction, or "bids" the most
 *   rents R C COMMAND TEXT C types the command with this number and TEXT after it where R is: what
 *                          happens. Whose timers end, who is saved and who leaves the game have the
 *                          events "timers", "save" and "gone". Whoever leaves stays in the land, so
 *                          that one sees what they have with them
 *   idles R                nobody wants anything of R: what happens
 *   sums C                 what a room costs C for a day with all that they have, how many of their
 *                          things count and how many are limited
 *   guests                 for each character their gold, what the inn asks for a day, whether they have
 *                          paid for as long as they stay away, and how often they have lost their link */

static void inn(void)
{
    struct char_data *keeper = who[number()];

    if (keeper->nr < 0) {
        fprintf(stderr, "a receptionist is of some kind\n");
        exit(2);
    }
    for (int kind = 0; kind <= top_of_mobt; kind++) mob_index[kind].func = 0;
    mob_index[keeper->nr].func = receptionist;
    if (!auction) CREATE(auction, AUCTION_DATA, 1);
    auction->item = 0;
    auction->buyer = auction->seller = 0;
}

static void auctions(void)
{
    /* Nobody looks at what it is. */
    static struct obj_data ware;
    bool sells = !strcmp(word(), "sells");

    auction->item = &ware;
    (sells ? auction->seller : auction->buyer) = who[number()];
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool rent_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "rents")) {
        struct char_data *keeper = who[number()], *ch = who[number()];
        int command = number();
        char *argument = text();
        served = receptionist(keeper, ch, command, argument, SPEC_CMD) != 0;
        tell();
        return true;
    } else if (!strcmp(kind, "idles")) {
        served = receptionist(who[number()], 0, 0, no_text, SPEC_IDLE) != 0;
        tell();
        return true;
    } else if (!strcmp(kind, "sums")) {
        struct char_data *ch = who[number()];
        struct obj_cost cost;
        /* Nobody has asked for it. */
        long asked = ch->rent_cost;
        OfferChar(ch, &cost, ch->in_room, FALSE);
        /* A god who has not so much pays nothing, and only `cost` has that. */
        long price = ch->rent_cost;
        ch->rent_cost = asked;
        printf("[%ld,%d,%d]\n", price, cost.no_carried, cost.lims);
        return true;
    } else if (!strcmp(kind, "guests")) {
        for (int c = 0; c < characters; c++)
            printf("%s[%d,%ld,%s,%d]", c ? "," : "[", GET_GOLD(who[c]), (long)who[c]->rent_cost,
                   IS_SET(who[c]->delete_flag, HOUSED) ? "true" : "false",
                   who[c]->drop_count);
        puts("]");
        return true;
    } else if (!strcmp(kind, "inn")) inn();
    else if (!strcmp(kind, "auctions")) auctions();
    else return false;
    puts("done");
    return true;
}
