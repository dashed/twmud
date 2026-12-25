// WRONG a_step_too_many_there_is_noticed: s/str_add\) >= 100|str_add >= 100/str_add > 100/
#include "constants.c"
#include "handler.c"

extern "C" void cpp_strength(sbyte *points, sh_int *percent, int steps)
{
    struct char_ability_data strength;

    strength.str = *points;
    strength.str_add = *percent;
    step_strength(&strength, steps);
    *points = strength.str;
    *percent = strength.str_add;
}

/* Only players have the limits of a race. */
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch) { return 0; }

extern "C" int cpp_heaviest_weapon(sbyte points, sh_int percent)
{
    ANYBODY(who);

    SET_BIT(who->specials.mob_act, ACT_ISNPC);
    who->abilities.str = points;
    who->abilities.str_add = percent;
    return str_app[STRENGTH_APPLY_INDEX(who)].wield_w;
}
