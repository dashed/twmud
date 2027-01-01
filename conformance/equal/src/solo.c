// PART solo-cap.part: fight.c /exp = GET_EXP(victim);/,/gain_exp(ch, exp);/
// WRONG higher_solo_cap_there_is_noticed: s/250000/250001/g
#include "structs.h"
#include "utils.h"

int cpp_gained;
void change_alignment(struct char_data *ch, struct char_data *victim) {}
void gain_exp(struct char_data *ch, int gain) { cpp_gained = gain; }

extern "C" int cpp_alone(EXP worth)
{
    ANYBODY(ch);
    ANYBODY(victim);
    EXP exp;

    GET_EXP(victim) = worth;
    cpp_gained = -1;
#include "solo-cap.part"
    return cpp_gained;
}
