// PART stabs.part: skills.c /^  mods = 0;$/,/^      AddHated(victim, ch);$/
// WRONG who_is_seen_stabs_better_there_is_noticed: s/!( ?CAN_SEE\(victim, ?ch\))/\1/
// WRONG one_in_a_hundred_less_there_is_noticed: s/number\(1, ?99\) ?<=/number(1,99) </
#include "../untold.h"
#define DRAWS 1
#include "../chance.h"
#include "skills.c"

struct stab {
    /* How they stand, and whether they escape the first skill that is tried on them, and the second. */
    bool circles, is_busy, sees_them, is_held, escapes[2];
    signed char attackers, position;
    unsigned long affected;
    /* Written here: nothing but the server writes how well somebody has learned something. */
    ubyte how_well;
};

struct comes {
    int so_many, skills[2], more[2], against[2];
    int blows, with, tires;
    bool turns;
};

struct stab *asked;
struct comes *came;

int NewSkillSave(struct char_data *ch, struct char_data *vic, int skill, int more, long immunes)
{
    int i = came->so_many++;

    if (i >= 2) return 0;
    came->skills[i] = skill;
    came->more[i] = more;
    came->against[i] = immunes;
    return asked->escapes[i];
}

int CAN_SEE(struct char_data *s, struct char_data *o) { return asked->sees_them; }
void pay_move(struct char_data *ch, int cost) { came->tires += cost; }
void stop_fighting(struct char_data *ch) { ch->specials.fighting = 0; }

/* The one who stabs begins, and whoever is stabbed can come after that. */
struct char_data *stabbed;
void set_fighting(struct char_data *ch, struct char_data *vict)
{
    ch->specials.fighting = vict;
    if (ch == stabbed) came->turns = true;
}

/* Both live on: whoever does not is no longer in a fight, and neither side goes on from there. */
void hit(struct char_data *ch, struct char_data *victim, int type)
{
    came->blows++;
    came->with = type;
}

int AddHated(struct char_data *ch, struct char_data *hated) { return 0; }
struct char_data *charm_master(struct char_data *ch) { return ch; }

static void goes_behind(struct char_data *ch, struct char_data *victim, int cmd)
{
    int mods;
#include "stabs.part"
    }
}

extern "C" void cpp_stabs(struct stab *is, struct comes *comes, struct chance *draws)
{
    ANYBODY(who);
    ANYBODY(whom);
    extern struct char_skill_data anybody_skills[MAX_SKILLS];

    asked = is;
    came = comes;
    drawn = draws;
    stabbed = whom;
    who->skills = anybody_skills;
    is->how_well = who->skills[SKILL_BACKSTAB].learned;
    whom->specials.fighting = is->is_busy ? who : 0;
    whom->specials.binded_by = is->is_held ? who : 0;
    whom->attackers = is->attackers;
    GET_POS(whom) = is->position;
    AFF_FLAGS(whom) = is->affected;
    goes_behind(who, whom, is->circles ? 376 : 0);
}
