// WRONG one_wrong_number_there_is_noticed: s/numattackers=4\+/numattackers=5+/
#include "../untold.h"
#include "fight.c"
#include "multiclass.c"

#define DRAWS 2
#include "../chance.h"

/* No web, and nobody dodges. */
bool affected_by_spell(struct char_data *ch, short skill) { return false; }
int percent(void) { return 100; }

/* Only players have the limits of a race. */
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch) { return 0; }

struct cpp_side { short hit_bonus, armor; signed char dexterity; unsigned char level; };

static void be(struct char_data *who, const struct cpp_side *side)
{
    SET_BIT(who->specials.mob_act, ACT_ISNPC);
    who->player.maxlevel = side->level;
    who->abilities.dex = side->dexterity;
    GET_HITROLL(who) = side->hit_bonus;
    GET_AC(who) = side->armor;
}

/* Says as well how good whoever strikes is at fighting blind: nobody but the server writes that. */
extern "C" bool cpp_hits(const struct cpp_side *by, const struct cpp_side *to, signed char attackers,
			 bool blind, bool has_skills, int *learned, struct chance *draws)
{
    ANYBODY(striker);
    ANYBODY(struck);
    extern struct char_skill_data anybody_skills[MAX_SKILLS];

    be(striker, by);
    be(struck, to);
    if (blind)
	SET_BIT(AFF_FLAGS(striker), AFF_BLIND);
    else
	REMOVE_BIT(AFF_FLAGS(striker), AFF_BLIND);
    /* No `?:`, in which C does not take an array beside a 0. */
    if (has_skills)
	striker->skills = anybody_skills;
    else
	striker->skills = 0;
    *learned = has_skills ? (int) striker->skills[SKILL_BLIND_FIGHTING].learned : 0;
    REMOVE_BIT(AFF_FLAGS(struck), AFF_PARALYSIS);
    REMOVE_BIT(AFF_FLAGS(struck), AFF_ILLUSION);
    REMOVE_BIT(AFF_FLAGS(struck), AFF_DODGE);
    GET_POS(struck) = POSITION_STANDING;
    struck->skills = 0;
    struck->attackers = attackers;
    drawn = draws;
    return HitOrMiss(striker, struck, 0) == TRUE;
}
