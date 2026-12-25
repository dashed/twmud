// WRONG one_wrong_number_there_is_noticed: s/,7,7,7,7,7,7}/,7,7,7,7,7,6}/
#define DRAWS 1
#include "../chance.h"
#include "utility.c"
#include "spell_parser.c"

extern "C" int cpp_is_saved(const ubyte levels[MAX_CLASS], const sh_int throws[5], bool is_god, int from,
			    int bonus, struct chance *chance)
{
    ANYBODY(who);
    int i;

    for (i = 0; i <= MAX_LEVEL_IND; i++)
	GET_LEVEL(who, i) = levels[i];
    for (i = 0; i < 5; i++)
	who->specials.apply_saving_throw[i] = throws[i];
    who->specials.mob_act = 0;
    who->player.trust = is_god;
    drawn = chance;
    return ImpSaveSpell(who, from, bonus);
}
