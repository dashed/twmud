// WRONG one_wrong_number_there_is_noticed: s/(hit\)) <= -11/\1 <= -12/
#include "fight.c"

extern "C" int cpp_position(int position, int hit_points, bool paralysed, bool mounted)
{
    ANYBODY(who);
    ANYBODY(mount);

    GET_POS(who) = position;
    GET_HIT(who) = hit_points;
    if (paralysed)
	SET_BIT(AFF_FLAGS(who), AFF_PARALYSIS);
    else
	REMOVE_BIT(AFF_FLAGS(who), AFF_PARALYSIS);
    MOUNTED(who) = mounted ? mount : 0;
    cpp_position_calls = 0;

    update_pos(who);
    return GET_POS(who);
}
