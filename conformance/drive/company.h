/* Who follows whom in a small land, for a driver that has land.h. */

#include "magicutils.h"

void fix_mob_bits(struct char_data *mob);

/* `follow C LEADER`: C follows LEADER, and nobody is told. */
static void company_follow(void)
{
    struct char_data *ch = who[number()], *leader = who[number()];
    struct follow_type *k;
    CREATE(k, struct follow_type, 1);
    k->follower = ch;
    k->next = leader->followers;
    leader->followers = k;
    ch->master = leader;
}

/* `charm C LEADER`: C obeys LEADER from now on, if they can follow: the end of spell_charm. */
static void company_charm(void)
{
    struct char_data *ch = who[number()], *leader = who[number()];
    if (!circle_follow(ch, leader)) {
        if (!IS_PC(ch)) fix_mob_bits(ch);
        if (ch->master) stop_follower(ch);
        add_follower(ch, leader, 0);
        MakeCharmed(leader, ch, GetMaxLevel(leader), SPELL_CHARM, 0);
    }
}
