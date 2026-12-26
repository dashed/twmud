// PART spells.part: spelltab.c /spello("acid rain"/,/^}/
// PART skills.part: spelltab.c /spello("sneak"/,/^}/
// PART victim.part: engine.c /^struct char_data .*get_a_victim /,/^}/
// WRONG a_kick_against_worse_armor_there_is_noticed the_second_part_is_worth_as_much: /^int logic_kick ?\(/,/^}/s/\/ ?10\)/\/ 11)/
// WRONG another_function_for_vines_there_is_noticed the_third_part_is_worth_as_much: s/logic_vine ?\(ch/logic_geyser(ch/
// WRONG a_saving_throw_of_nineteen_there_is_noticed the_first_part_is_worth_as_much: /^int logic_saves/,/^}/s/save ?>= ?20/save >= 19/
/* These are answered here. */
#define Find_Att_by_Race attributes_from_the_table
#define has_place_for_more has_place_for_more_by_the_list
#define log_msg log_msg_by_the_clock
#define buf buf_of_utility
#include "utility.c"
#undef Find_Att_by_Race
#undef has_place_for_more
#undef log_msg
#undef buf
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch);
int has_place_for_more(struct char_data *ch);
void log_msg(const char *text) {}
#include "constants.c"
#include "multiclass.c"
#include "spell_parser.c"
#include "fight.h"
#include "handler.h"
#include "limits.h"
#include "race.h"

/* A power of e is more than Kani can calculate with. Whoever comes to it says so. */
int asked_for_a_power;
extern "C" double power_of_e(double power)
{
    asked_for_a_power = 1;
    return 0;
}
#define exp power_of_e
#include "englogic.c"
#undef exp

/* One of the two, and what the server looks up about them elsewhere. */
struct side {
    unsigned immune, resistant, susceptible;
    unsigned long affected, more, is, under[6];
    int alignment, hit_points, most_hit_points, weapon;
    sh_int armor, saving_throws[5], mana, movement, most_movement;
    ubyte levels[MAX_LEVEL_IND + 1], level;
    sbyte dexterity, intelligence, wisdom, position;
    byte attackers;
    bool is_undead, is_a_player, fights, rides, is_armed, has_shield;
};
const struct side *of_one, *of_other;
struct char_data *cpp_one, *cpp_other;
const struct side *side_of(struct char_data *who) { return who == cpp_one ? of_one : of_other; }

int hit_limit(struct char_data *ch) { return side_of(ch)->most_hit_points; }
int move_limit(struct char_data *ch) { return side_of(ch)->most_movement; }
bool affected_by_spell(struct char_data *ch, short skill)
{
    return side_of(ch)->under[skill / 64] >> skill % 64 & 1;
}
/* No race limits anybody by more than it does a monster. */
struct player_race_max_atts cpp_limits;
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch)
{
    cpp_limits.dex_max = cpp_limits.int_max = cpp_limits.wis_max = 25;
    return &cpp_limits;
}

/* Where they are and when, and who follows the monster. */
struct around {
    bool outdoors, wilderness, is_dark, leads;
    int sky;
};
const struct around *cpp_around;
struct weather_data weather_info;
struct room_data cpp_room;
struct room_data *real_roomp(room_num virt)
{
    cpp_room.room_flags = cpp_around->outdoors ? 0 : INDOORS;
    return &cpp_room;
}
int wilderness(struct char_data *ch) { return cpp_around->wilderness; }
int has_place_for_more(struct char_data *ch) { return cpp_around->leads; }
struct char_data *FindVictim(struct char_data *ch) { return cpp_other; }

int is_taught;
void is_given(struct char_data *ch, int skill, int percent)
{
    is_taught = !is_taught && ch == cpp_one && skill == SKILL_DISARM && percent == 90 ? 1 : -1;
}

void looks_like(struct char_data *who, const struct side *is, struct obj_data *weapon)
{
    int i;

    /* BestMagicClass reports the name when all levels are zero. */
    who->player.short_descr = 0;
    who->M_immune = is->immune;
    who->immune = is->resistant;
    who->susc = is->susceptible;
    who->specials.affected_by[0] = is->affected;
    who->specials.affected_by[1] = is->more;
    who->specials.mob_act = is->is_a_player ? is->is & ~ACT_ISNPC : is->is | ACT_ISNPC;
    who->specials.alignment = is->alignment;
    who->points.hit = is->hit_points;
    who->points.max_hit = is->most_hit_points;
    who->points.mana = is->mana;
    who->points.move = is->movement;
    who->points.armor = is->armor;
    for (i = 0; i < 5; i++)
	who->specials.apply_saving_throw[i] = is->saving_throws[i];
    for (i = 0; i <= MAX_LEVEL_IND; i++)
	GET_LEVEL(who, i) = is->levels[i];
    who->player.maxlevel = is->level;
    who->abilities.dex = is->dexterity;
    who->abilities.intel = is->intelligence;
    who->abilities.wis = is->wisdom;
    who->specials.position = is->position;
    who->attackers = is->attackers;
    who->race = is->is_undead ? RACE_UNDEAD : RACE_HUMAN;
    who->specials.fighting = is->fights ? who : 0;
    who->specials.mounted_on = is->rides ? who : 0;
    weapon->obj_flags.value[3] = is->weapon;
    who->equipment[WIELD] = is->is_armed ? weapon : 0;
    who->equipment[WEAR_SHIELD] = is->has_shield ? weapon : 0;
}

/* The server's get_a_victim has the exception for dispel magic. */
#include "victim.part"

struct char_data *for_whom(struct char_data *ch, int number, int targets)
{
    struct spell_info ability;
    ability.number = number;
    ability.targets = targets;
    return get_a_victim(ch, &ability);
}

struct judgment {
    int worth, by_level, disarm;
};

/* The whole table once for the same two, in the order of assign_spell_pointers.
   The judges change nobody: is_given above only records the request. */
#define NONE_0 none, 0
#define THE_SECOND(first, second, ...) second
#define JUDGES(none, call) THE_SECOND(none, call, 0)
#define spello(name, number, beats, position, mana, cast, logic, pre, targets, modifiers, learned) \
    if (first <= number && number <= last) { \
	struct char_data *vict = for_whom(ch, number, targets); \
	asked_for_a_power = is_taught = 0; \
	all[number].worth = vict ? JUDGES(NONE_##logic, logic(ch, vict)) : 0; \
	all[number].by_level = asked_for_a_power; \
	all[number].disarm = is_taught; \
    }
void judge_spells(struct char_data *ch, int first, int last, struct judgment *all)
{
#include "spells.part"

void judge_skills(struct char_data *ch, int first, int last, struct judgment *all)
{
#include "skills.part"
#undef spello

extern "C" void cpp_judges(const struct side *one, const struct side *other, const struct around *around,
                           int first, int last, struct judgment *all)
{
    ANYBODY(who);
    ANYBODY(whom);
    /* No file has these two either, so all else of an item can be anything. */
    extern struct obj_data any_weapon, any_other_weapon;

    cpp_one = who;
    cpp_other = other ? whom : 0;
    of_one = one;
    of_other = other;
    looks_like(who, one, &any_weapon);
    if (other)
	looks_like(whom, other, &any_other_weapon);
    cpp_around = around;
    weather_info.sky = around->sky;
    weather_info.sunlight = around->is_dark ? SUN_DARK : SUN_LIGHT;
    judge_spells(who, first, last, all);
    judge_skills(who, first, last, all);
}
