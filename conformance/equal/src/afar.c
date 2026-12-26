// PART afar.part: fight.c /^   calc_thaco = CalcThaco(ch);$/,/^   if ((calc_thaco-number/
// WRONG the_other_immunity_there_is_noticed: s/who->M_immune = is->by_immune/who->M_immune = is->target_immune/
// WRONG somebody_who_sits_is_harder_to_hit_there_is_noticed: s/calc_thaco ?\+= ?5/calc_thaco -= 5/
// WRONG one_wrong_number_of_the_table_there_is_noticed: s/100, ?35, ?35, ?34, ?34, ?33/100,35,35,34,34,34/
#include "../untold.h"
#define DRAWS 1
#include "../chance.h"
/* These are answered here. */
#define Find_Att_by_Race attributes_from_the_table
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch);
#define buf buf_of_utility
#include "utility.c"
#define log_msg(...) untold()
#undef Find_Att_by_Race
#undef buf
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch);
#include "constants.c"
#include "multiclass.c"
#include "fight.c"

struct shot {
    /* Of whoever throws. */
    int rooms;
    sh_int hit_bonus, percent;
    ubyte levels[11];
    sbyte strength;
    bool is_monster;
    /* Of whom it comes to. */
    sbyte dexterity, position;
    sh_int armor;
    unsigned by_immune, target_immune;
    unsigned long affected;
};

/* A race cuts what is known of somebody. Here it is known already: gods have no such limits. */
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch) { return 0; }

static bool finds(struct char_data *ch, struct char_data *targ, int range)
{
    int calc_thaco, victim_ac;
#include "afar.part"
        return false;
    }
    return true;
}

extern "C" bool cpp_finds(const struct shot *is, struct chance *draws)
{
    ANYBODY(who);
    ANYBODY(whom);

    drawn = draws;
    who->specials.mob_act = is->is_monster ? ACT_ISNPC : 0;
    who->player.trust = TRUST_IMP;
    for (int i = 0; i < 11; i++) who->player.level[i] = is->levels[i];
    who->abilities.str = is->strength;
    who->abilities.str_add = is->percent;
    GET_HITROLL(who) = is->hit_bonus;
    whom->specials.mob_act = ACT_ISNPC;
    whom->abilities.dex = is->dexterity;
    GET_POS(whom) = is->position;
    GET_AC(whom) = is->armor;
    who->M_immune = is->by_immune;
    whom->M_immune = is->target_immune;
    AFF_FLAGS(whom) = is->affected;
    return finds(who, whom, is->rooms);
}
