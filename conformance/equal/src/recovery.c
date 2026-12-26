// WRONG a_year_too_few_there_is_noticed: s/age <= 44/age <= 43/
// WRONG another_rest_there_is_noticed: s/gain ?>> ?6/gain>>5/
/* A gain asks for three at most. */
#define DRAWS 3
#include "../chance.h"
/* What the functions below ask for is answered here, and what utility.c has of the same name is not. */
#define age age_by_the_clock
#define Find_Att_by_Race attributes_from_the_table
#define buf buf_of_utility
#include "utility.c"
#undef age
#undef Find_Att_by_Race
#undef buf
struct time_info_data age(struct char_data *ch);
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch);
#include "limits.c"
#include "periodic.c"
#include "multiclass.c"
#include "magic.c"

/* All that the functions look at. */
struct somebody {
    unsigned long flags, affected;
    long room_flags;
    int hit;
    sh_int race, years, month, mana, movement;
    ush_int classes;
    sbyte position, full, thirst, sector, constitution;
    ubyte level, meditation, told;
    ubyte levels[MAX_LEVEL_IND + 1];
};

struct somebody *asked;
struct time_info_data time_info;

struct time_info_data age(struct char_data *ch)
{
    struct time_info_data since;

    since.hours = since.day = since.month = 0;
    since.year = asked->years;
    return since;
}

struct room_data *real_roomp(room_num virt)
{
    extern struct room_data any_room;

    return &any_room;
}

struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch)
{
    extern struct player_race_max_atts any_race;

    return &any_race;
}

void send_to_char(const char *messg, struct char_data *ch) { asked->told++; }

struct char_data *who_is(struct somebody *is, struct chance *draws)
{
    ANYBODY(who);
    extern struct char_skill_data anybody_skills[MAX_SKILLS];
    struct room_data *room = real_roomp(0);
    int i;

    asked = is;
    drawn = draws;
    time_info.month = is->month;
    room->sector_type = is->sector;
    room->room_flags = is->room_flags;
    who->specials.mob_act = is->flags;
    AFF_FLAGS(who) = is->affected;
    GET_POS(who) = is->position;
    GET_COND(who, FULL) = is->full;
    GET_COND(who, THIRST) = is->thirst;
    GET_RACE(who) = is->race;
    who->player.clss = is->classes;
    who->player.maxlevel = is->level;
    for (i = 0; i <= MAX_LEVEL_IND; i++)
	GET_LEVEL(who, i) = is->levels[i];
    who->points.max_hit = is->hit;
    who->points.max_mana = is->mana;
    who->points.max_move = is->movement;
    who->skills = anybody_skills;
    /* How these two come about is not for this. */
    is->constitution = GET_CON(who);
    is->meditation = who->skills[SKILL_MEDITATE].learned;
    return who;
}

extern "C" int cpp_most_hit_points(struct somebody *is, struct chance *draws)
{
    return hit_limit(who_is(is, draws));
}

extern "C" int cpp_most_mana(struct somebody *is, struct chance *draws)
{
    return mana_limit(who_is(is, draws));
}

extern "C" int cpp_most_movement(struct somebody *is, struct chance *draws)
{
    return move_limit(who_is(is, draws));
}

extern "C" int cpp_hit_gain(struct somebody *is, struct chance *draws)
{
    struct char_data *ch = who_is(is, draws);
    feels_at_home(ch);
    return hit_gain(ch);
}

extern "C" int cpp_mana_gain(struct somebody *is, struct chance *draws)
{
    return mana_gain(who_is(is, draws));
}

extern "C" int cpp_movement_gain(struct somebody *is, struct chance *draws)
{
    return move_gain(who_is(is, draws));
}
