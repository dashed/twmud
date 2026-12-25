// WRONG a_throw_for_another_there_is_noticed: s/apply_saving_throw\[1\] \+= mod/apply_saving_throw[2] += mod/
// WRONG a_weight_that_stays_there_is_noticed: s/mod = -mod;/mod = loc == 10 ? 0 : -mod;/
#include "../untold.h"
#undef snprintf
#define snprintf(...) untold()
#define log_msg(...) untold()
#include "handler.c"
#include "multiclass.c"

/* All of somebody that a change can reach, but for what they have learned: that is in skill.c. */
struct seen {
    long flags, more_flags, born;
    unsigned resistant, immune, susceptible;
    int weight, height, hit;
    /* Their strength with nothing that changes it, and how far everything together moves it. */
    int steps;
    sh_int own_percent, percent;
    sh_int mana, movement, armor, hit_bonus, damage_bonus, throws[5];
    sbyte own_strength, strength, dexterity, intelligence, wisdom, constitution, charisma;
    sbyte sex, dice, sides;
};

/* It decides whether the dice of their hands end at 127, which is as much as they can hold. */
int IsHumanoid(struct char_data *ch)
{
    extern bool anybody_is_humanoid;

    return anybody_is_humanoid;
}

/* Only players have the limits of a race. */
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch) { return 0; }

extern "C" void cpp_change(struct seen *is, sbyte on, long by, long flags, bool begins)
{
    ANYBODY(who);
    struct char_skill_data *none = 0;
    extern struct char_skill_data anybody_skill;
    /* Only so that the whole file has the class that the cut has. */
    int learned = anybody_skill.learned;
    int i;

    AFF_FLAGS(who) = is->flags;
    AFF2_FLAGS(who) = is->more_flags;
    who->player.time.birth = is->born;
    who->immune = is->resistant;
    who->M_immune = is->immune;
    who->susc = is->susceptible;
    GET_WEIGHT(who) = is->weight;
    GET_HEIGHT(who) = is->height;
    who->points.max_hit = is->hit;
    who->str_steps = is->steps;
    who->own_str.str = is->own_strength;
    who->own_str.str_add = is->own_percent;
    who->abilities.str = is->strength;
    who->abilities.str_add = is->percent;
    who->points.max_mana = is->mana;
    who->points.max_move = is->movement;
    GET_AC(who) = is->armor;
    GET_HITROLL(who) = is->hit_bonus;
    GET_DAMROLL(who) = is->damage_bonus;
    for (i = 0; i < 5; i++)
	who->specials.apply_saving_throw[i] = is->throws[i];
    who->abilities.dex = is->dexterity;
    who->abilities.intel = is->intelligence;
    who->abilities.wis = is->wisdom;
    who->abilities.con = is->constitution;
    who->abilities.cha = is->charisma;
    GET_SEX(who) = is->sex;
    who->specials.damnodice = is->dice;
    who->specials.damsizedice = is->sides;
    who->skills = none;

    affect_modify(who, on, by, flags, begins);

    is->flags = AFF_FLAGS(who);
    is->more_flags = AFF2_FLAGS(who);
    is->born = who->player.time.birth;
    is->resistant = who->immune;
    is->immune = who->M_immune;
    is->susceptible = who->susc;
    is->weight = GET_WEIGHT(who);
    is->height = GET_HEIGHT(who);
    is->hit = who->points.max_hit;
    is->steps = who->str_steps;
    is->own_strength = who->own_str.str;
    is->own_percent = who->own_str.str_add;
    is->strength = who->abilities.str;
    is->percent = who->abilities.str_add;
    is->mana = who->points.max_mana;
    is->movement = who->points.max_move;
    is->armor = GET_AC(who);
    is->hit_bonus = GET_HITROLL(who);
    is->damage_bonus = GET_DAMROLL(who);
    for (i = 0; i < 5; i++)
	is->throws[i] = who->specials.apply_saving_throw[i];
    is->dexterity = who->abilities.dex;
    is->intelligence = who->abilities.intel;
    is->wisdom = who->abilities.wis;
    is->constitution = who->abilities.con;
    is->charisma = who->abilities.cha;
    is->sex = GET_SEX(who);
    is->dice = who->specials.damnodice;
    is->sides = who->specials.damsizedice;
}
