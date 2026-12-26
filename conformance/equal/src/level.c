// WRONG a_level_for_less_there_is_noticed: s/lvl >= ?125/lvl >= 126/
#include "../untold.h"
#include "exp.c"
#include "spec_mobs.c"

/* What they read, and who hears of it. */
void send_to_char(const char *messg, struct char_data *ch) {}
void set_title(struct char_data *ch) {}

/* What comes with a level is compared where somebody plays: here it is the level alone. */
void advance_level(struct char_data *ch, int clss) { GET_LEVEL(ch, clss) += 1; }

/* Whether they rise, and what they have afterwards. */
extern "C" bool cpp_gains_a_level(long long *experience, unsigned char levels[11], int clss)
{
    ANYBODY(pupil);

    REMOVE_BIT(pupil->specials.mob_act, ACT_ISNPC);
    GET_EXP(pupil) = *experience;
    for (int i = 0; i < 11; i++)
	GET_LEVEL(pupil, i) = levels[i];
    bool rises = GainLevel(pupil, clss);
    *experience = GET_EXP(pupil);
    for (int i = 0; i < 11; i++)
	levels[i] = GET_LEVEL(pupil, i);
    return rises;
}
