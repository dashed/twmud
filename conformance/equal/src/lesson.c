// WRONG a_lesson_without_a_session_there_is_noticed: s/spells_to_learn <= 0/spells_to_learn < 0/
#include "../untold.h"
/* First, or CBMC does not know how long the table is when a lesson looks there. */
#include "constants.c"
#include "spec_mobs.c"

/* Of the pupil and the skill: see struct There in lesson.rs. */
struct cpp_asked {
    unsigned char least;
    bool is_skill, for_pure;
    int master;
    unsigned char level;
    bool is_pure;
    signed char sessions;
    int known;
    signed char intelligence;
};

/* What they read. */
void send_to_char(const char *messg, struct char_data *ch) {}
void cprintf(struct char_data *ch, const char *format, ...) {}

/* The skill that they mean: anything but what counts is unknown. */
struct spell_info *cpp_spell;
struct spell_info *locate_spell(char *name, int exact) { return cpp_spell; }

/* No race can have more than 25 of an ability, and what somebody has is within the bounds of theirs. */
struct player_race_max_atts cpp_most;
struct player_race_max_atts *Find_Att_by_Race(struct char_data *ch)
{
    return &cpp_most;
}

bool cpp_is_pure;
int HowManyClasses(struct char_data *ch) { return cpp_is_pure ? 1 : 2; }

int cpp_known;
int has_learned(struct char_data *ch, int skill) { return cpp_known; }
void learns(struct char_data *ch, int skill, int percent) { cpp_known = percent; }

extern "C" bool cpp_teaches(const struct cpp_asked *asked, signed char *sessions, int *known)
{
    ANYBODY(pupil);
    struct spell_info spell;

    REMOVE_BIT(pupil->specials.mob_act, ACT_ISNPC);
    spell.targets = (asked->is_skill ? TAR_SKILL : 0) | (asked->for_pure ? TAR_PURE_CLASS : 0);
    spell.min_level[MAGE_LEVEL_IND] = asked->least;
    cpp_spell = &spell;
    GET_LEVEL(pupil, MAGE_LEVEL_IND) = asked->level;
    pupil->specials.spells_to_learn = asked->sessions;
    pupil->abilities.intel = asked->intelligence;
    cpp_most.int_max = 25;
    cpp_is_pure = asked->is_pure;
    cpp_known = asked->known;
    PracSpell(pupil, asked->master, MAGE_LEVEL_IND, 0);
    *sessions = pupil->specials.spells_to_learn;
    *known = cpp_known;
    return *sessions != asked->sessions;
}
