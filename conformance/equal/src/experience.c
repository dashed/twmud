// EVERY int gain: (int)(gain * .65) = (int)((long long) gain * 13 / 20)
// EVERY int max: (int)(max * .65) = (int)((long long) max * 13 / 20)
// EVERY int gain: (int)(gain *.75) = (int)((long long) gain * 3 / 4)
// EVERY int max: (int)(max * .75) = (int)((long long) max * 3 / 4)
// WRONG one_wrong_number_there_is_noticed: s/gain \* 3 \/ 4/gain * 4 \/ 5/
// WRONG a_healer_learns_more_there_is_noticed: /^void gain_exp_heal\([^;]*$/,/^}/s/gain ?\*= ?2/gain *= 3/
// WRONG a_point_kept_there_is_noticed: s/\+= ?gain;/+= gain + (gain == -1003);/
#include <limits.h>
#include <time.h>
#include "../untold.h"

/* A line for the log, with the time: slog(). */
char cpp_time[2];
#define fprintf(...) untold()
#define time(now) 0
#define localtime(now) 0
#define asctime(time) cpp_time
#define strlen(text) 1

#include "exp.c"
#include "utility.c"

/* The log has other words for the time while a signal is handled. */
volatile int handling_signal = 0;

/* What classes they have. How the server counts them is compared where a player is played. */
int cpp_classes, cpp_lowest, cpp_highest;
int HowManyClasses(struct char_data *ch) { return cpp_classes; }
int GetMinLevel(struct char_data *ch) { return cpp_lowest; }
int GetMaxLevel(struct char_data *ch) { return cpp_highest; }

/* What they are told, and who hears of it. */
void send_to_char_formatted(const char *messg, struct char_data *ch) {}
struct char_data *charm_master(struct char_data *ch) { return ch; }
bool mob_wait_state(struct char_data *ch, int cycle) { return true; }
void add_char_to_hero_list(struct char_data *ch) {}
int SaveChar(struct char_data *ch, int in_room, int get_offer, enum flush_save flush) { return 1; }

/* Nobody has a title here. */
extern const struct title_type titles[MAX_LEVEL_IND+1][ABS_MAX_LVL+1] = { { { 0, 0 } } };

struct cpp_learner { int classes, lowest, highest; };

extern "C" long long cpp_gains(long long before, const struct cpp_learner *who, int gain, bool by_healing)
{
    ANYBODY(learner);
    /* Someone's line is looked at only behind other calls, so the cut has to be told of it. */
    (void) sizeof(struct descriptor_data);

    REMOVE_BIT(learner->specials.mob_act, ACT_ISNPC);
    learner->player.trust = 0;
    GET_EXP(learner) = before;
    cpp_classes = who->classes;
    cpp_lowest = who->lowest;
    cpp_highest = who->highest;
    buf[0] = 0;
    if (by_healing)
	gain_exp_heal(learner, gain);
    else
	gain_exp(learner, gain);
    return GET_EXP(learner);
}
