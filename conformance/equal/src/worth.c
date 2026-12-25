// WRONG another_factor_there_is_noticed: s/2\.33/2.34/
#include "db.mobile.c"

extern "C" EXP cpp_experience(sh_int attacks, int hit_points, const byte dice[2], sh_int armor,
			      const sbyte abilities[5], ubyte level)
{
    ANYBODY(mob);

    mob->mult_att = attacks;
    mob->points.max_hit = hit_points;
    mob->specials.damnodice = dice[0];
    mob->specials.damsizedice = dice[1];
    mob->points.armor = armor;
    mob->abilities.str = abilities[0];
    mob->abilities.intel = abilities[1];
    mob->abilities.wis = abilities[2];
    mob->abilities.dex = abilities[3];
    mob->abilities.con = abilities[4];
    GET_LEVEL(mob, WARRIOR_LEVEL_IND) = level;
    return balance_exp(mob);
}
