// WRONG one_wrong_end_there_is_noticed: s/sum > 255/sum > 256/
#include "handler.c"

/* Nothing yet: all of it is 0. */
struct char_skill_data knows[MAX_SKILLS];

/* As many as skill.rs has. */
#define CHANGES 2

extern "C" int cpp_skill(int skill, int learned, const sbyte *on, const long *by)
{
    ANYBODY(who);
    int i;

    /* A player in their own body. In another shape they learn in their own, too. */
    who->specials.mob_act = 0;
    who->skills = knows;
    learns(who, skill, learned);
    for (i = 0; i < CHANGES; i++)
	change_skill(who, on[i], by[i]);
    return knows[skill].learned;
}
