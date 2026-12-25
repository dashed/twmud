// WRONG one_wrong_pace_there_is_noticed: s/attks ?>> ?1/attks >> 2/g
#define DRAWS 14
#include "../chance.h"
#include "fight.c"
#include "multiclass.c"

/* All that the function looks at. */
struct fighter {
    long flags, more_flags;
    sh_int own, bonus;
    bool has_limbs;
    ubyte shifter, limb, melee[11];
};

struct fighter *asked;

bool affected_by_spell(struct char_data *ch, short skill)
{
    return skill == SKILL_LIMB && asked->has_limbs;
}

extern "C" int cpp_attacks(struct fighter *is, struct chance *draws)
{
    static const int melee[11] = {SKILL_MELEE1, SKILL_MELEE2, SKILL_MELEE3, SKILL_MELEE4,
				  SKILL_MELEE5, SKILL_MELEE6, SKILL_MELEE7, SKILL_MELEE8,
				  SKILL_MELEE9, SKILL_MELEE10, SKILL_MELEE11};
    ANYBODY(who);
    extern struct char_skill_data anybody_skills[MAX_SKILLS];
    int i, blows;

    asked = is;
    drawn = draws;
    who->specials.mob_act = is->flags;
    AFF2_FLAGS(who) = is->more_flags;
    who->mult_att = is->own;
    who->specials.bonus_attks = is->bonus;
    GET_LEVEL(who, SHIFTER_LEVEL_IND) = is->shifter;
    who->skills = anybody_skills;
    /* How well they have learned these is not for this. */
    is->limb = who->skills[SKILL_LIMB].learned;
    for (i = 0; i < 11; i++)
	is->melee[i] = who->skills[melee[i]].learned;

    blows = get_attack_count(who);
    is->bonus = who->specials.bonus_attks;
    return blows;
}
