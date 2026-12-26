// WRONG resistance_as_good_as_immunity_there_is_noticed: s,chance /= 2,chance /= 4,
// WRONG a_stun_half_as_long_there_is_noticed: s,duration ?/= ?4,duration /= 2,
// WRONG one_wrong_border_there_is_noticed: s/border = 70/border = 65/
// WRONG a_weakness_that_helps_there_is_noticed: s/mod ?\+= ?-3/mod += 3/
// PART hypnosis.part: skills.c /int mod = 0;/,/^    }$/
#define DRAWS 2
#include "../chance.h"
/* These two are answered here. */
#define skill_chance skill_chance_by_the_table
#define Find_Att_by_Race attributes_from_the_table
#define buf buf_of_utility
#include "utility.c"
#undef skill_chance
#undef Find_Att_by_Race
#undef buf
byte skill_chance(struct char_data *ch, int skill);
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch);
#include "constants.c"
#include "multiclass.c"
#include "skills.c"

/* What counts of either of the two. */
struct contender {
    int weight, height;
    unsigned immune, resistant, susceptible;
    sh_int armor;
    sbyte strength, dexterity, intelligence, wisdom, constitution, charisma;
    ubyte level;
};

int learned;
byte skill_chance(struct char_data *ch, int skill) { return learned; }

/* None of the three throws more than one. */
int dice(int times, int size) { return times == 1 ? number(1, size) : 0; }

/* Only players have the limits of a race. What is below these any monster can have. */
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch) { return 0; }

void looks_like(struct char_data *who, const struct contender *is)
{
    who->specials.mob_act = ACT_ISNPC;
    who->abilities.str = is->strength;
    who->abilities.dex = is->dexterity;
    who->abilities.intel = is->intelligence;
    who->abilities.wis = is->wisdom;
    who->abilities.con = is->constitution;
    who->abilities.cha = is->charisma;
    who->points.armor = is->armor;
    who->player.weight = is->weight;
    who->player.height = is->height;
    who->player.maxlevel = is->level;
    who->M_immune = is->immune;
    who->immune = is->resistant;
    who->susc = is->susceptible;
}

extern "C" int cpp_goes_well(const struct contender *one, const struct contender *other, bool has_other, int base,
			     int against, int counts, bool is_skill, sbyte how_well, struct chance *chance)
{
    ANYBODY(who);
    ANYBODY(whom);

    looks_like(who, one);
    looks_like(whom, other);
    learned = how_well;
    drawn = chance;
    return SkillChance(who, has_other ? whom : 0, base, against, counts, is_skill);
}

extern "C" int cpp_rounds(const struct contender *one, const struct contender *other, int skill)
{
    ANYBODY(who);
    ANYBODY(whom);

    looks_like(who, one);
    looks_like(whom, other);
    return CalcStunDuration(who, whom, skill);
}

extern "C" int cpp_outdoes(const struct contender *one, const struct contender *other, int clss, ubyte level,
			   struct chance *chance)
{
    ANYBODY(who);
    ANYBODY(whom);

    looks_like(who, one);
    looks_like(whom, other);
    GET_LEVEL(who, clss) = level;
    drawn = chance;
    return SkillSave(clss, who, whom);
}

static int hold_of_their_mind(struct char_data *victim, struct char_data *ch)
{
#include "hypnosis.part"
    return mod;
}

extern "C" int cpp_hold(const struct contender *one, const struct contender *other)
{
    ANYBODY(who);
    ANYBODY(whom);

    looks_like(who, one);
    looks_like(whom, other);
    return hold_of_their_mind(whom, who);
}
