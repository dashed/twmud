// WRONG a_mistake_of_whoever_knows_nothing_there_is_noticed: s/had > 0/had >= 0/
#include "../untold.h"
#define DRAWS 1
#include "../chance.h"
#include "utility.c"

void send_to_char(const char *messg, struct char_data *ch) {}

int cpp_known;
int has_learned(struct char_data *ch, int skill) { return cpp_known; }
void learns(struct char_data *ch, int skill, int percent) { cpp_known = percent; }

extern "C" int cpp_knows_after_a_mistake(int known, struct chance *chance)
{
    ANYBODY(who);
    struct char_skill_data any;

    who->skills = &any;
    cpp_known = known;
    drawn = chance;
    LearnFromMistake(who, SKILL_DOORBASH, 0, 90);
    return cpp_known;
}
