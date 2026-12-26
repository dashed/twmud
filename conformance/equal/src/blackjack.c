// PART seat.part: casino.c /^struct bj_players {$/,/^};$/
// PART points.part: casino.c /^int min_bj_score ( int inx )$/,$
// PART opening.part: casino.c /^    if ((((bj_data.*\.hand\[0\]/,/^  } else {$/
// PART draw.part: casino.c /^    while ( l1 < 17 )$/,/^    {$/
// PART over.part: casino.c /^      if ( l1 > 21 )$/,/^      }$/
// PART result.part: casino.c /^    if ( pbest > dbest )$/,/^    bj_data\[inx\].bet = 0;$/
// PART hit.part: casino.c /^  if ( min_bj_score (inx) > 21 )$/,/^  }$/
// PART receives.part: utility.c /^void casino_gets(int amount)$/,/^}$/
// WRONG stays_on_sixteen_there_is_noticed: s/l1 *< *17/l1 < 16/
// WRONG an_even_prize_there_is_noticed: s/2\.5/2.0/g
#include "config.h"
#include <string.h>
#include <stdlib.h>
#include <stdio.h>
#include "structs.h"
#include "utils.h"
#include "seat.part"

/* One seat, freshly set for each call. The same cards go to both sides to compare
 * each way of counting them with the same hand in Rust. */
struct bj_players bj_data[1];
int CASINO_BANK;

#include "points.part"
#include "receives.part"

extern "C" void cpp_points(unsigned char *cards, int n, int *low, int *high, int *dealer)
{
    int i;
    bj_data[0].np = n;
    bj_data[0].nd = n;
    for (i = 0; i < n; ++i) {
        bj_data[0].hand[i] = cards[i];
        bj_data[0].dealer[i] = cards[i];
    }
    *low = min_bj_score(0);
    *high = best_bj_score(0);
    *dealer = best_bj_dealer(0);
}

struct amounts {
    int bank, prize, bet, lines;
};

/* What goes to add_gold, before the purse may cut it. The amounts that fit and
 * the actual words are checked in the game. */
#define add_gold(ch, coins) (seen->prize += (coins))
#define send_to_char(text, ch) (++seen->lines)

extern "C" void cpp_deals(struct amounts *seen, unsigned char *cards)
{
    int inx = 0;
    CASINO_BANK = seen->bank;
    bj_data[inx].bet = seen->bet;
    bj_data[inx].hand[0] = cards[0];
    bj_data[inx].hand[1] = cards[1];
    bj_data[inx].dealer[0] = cards[2];
    bj_data[inx].dealer[1] = cards[3];

    /* A player in the casino with a valid bet. The cut ends at the else. */
    if (1) {
#include "opening.part"
    }
    seen->bet = bj_data[inx].bet;
    seen->bank = CASINO_BANK;
}

/* Given both scores, does the dealer draw again? If so, the result is still
 * open and no gold has changed hands. Otherwise this is the last score. */
static void decide(struct amounts *seen, int pbest, int dbest)
{
    int inx = 0, l1 = dbest;
#include "draw.part"
        return;
    }
#include "over.part"
#include "result.part"
}

extern "C" void cpp_stays(struct amounts *seen, int player, int dealer)
{
    CASINO_BANK = seen->bank;
    bj_data[0].bet = seen->bet;
    decide(seen, player, dealer);
    seen->bet = bj_data[0].bet;
    seen->bank = CASINO_BANK;
}

/* The least score itself is compared above. */
#define min_bj_score(inx) low
extern "C" void cpp_hits(struct amounts *seen, int low)
{
    int inx = 0;
    CASINO_BANK = seen->bank;
    bj_data[inx].bet = seen->bet;
#include "hit.part"
    seen->bet = bj_data[inx].bet;
    seen->bank = CASINO_BANK;
}
