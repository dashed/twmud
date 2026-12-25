// WRONG one_wrong_share_there_is_noticed: s/50 \* 5/51 * 5/
#include "multiclass.c"
#include "fight.c"

extern "C" int cpp_alignment(int own, int of_the_dead, bool paladin)
{
    ANYBODY(who);
    ANYBODY(dead);

    /* Whoever plays it. A monster stays where it stands, and the rule is not asked. */
    REMOVE_BIT(who->specials.mob_act, ACT_ISNPC);
    if (paladin)
	SET_BIT(who->player.clss, CLASS_PALADIN);
    else
	REMOVE_BIT(who->player.clss, CLASS_PALADIN);
    GET_ALIGNMENT(who) = own;
    GET_ALIGNMENT(dead) = of_the_dead;

    change_alignment(who, dead);
    return GET_ALIGNMENT(who);
}
