// WRONG a_half_for_a_third_there_is_noticed: s/\(GetThirdMaxLev\(ch\) ?\/ ?3\)/(GetThirdMaxLev(ch)\/2)/
#include "../untold.h"
#include "multiclass.c"
#include "act.offensive.c"

/* What the function asks of others: they try, and the first way that they look is open. */
int number(int from, int to) { return to == 9 ? 9 : 0; }
bool affected_by_spell(struct char_data *ch, short skill) { return false; }
int MoveOne(struct char_data *ch, int dir) { return 1; }

struct room_data *real_roomp(room_num virt)
{
    extern struct room_data any_room;

    return &any_room;
}

/* What it costs them. */
int lost;
void gain_exp(struct char_data *ch, int gain) { lost = -gain; }

/* What else comes of it. */
void send_to_char_formatted(const char *text, struct char_data *ch) {}
bool saves_spell(struct char_data *ch, sh_int save_type, long mod) { return true; }
int AddFeared(struct char_data *ch, struct char_data *feared) { return 0; }
void SetHunting(struct char_data *ch, struct char_data *tch) {}
void stop_opponents(struct char_data *ch, int room) {}
void stop_fighting(struct char_data *ch) {}
void gets_up(struct char_data *ch) {}
struct char_data *charm_master(struct char_data *ch) { return ch; }
bool mob_wait_state(struct char_data *ch, int cycle) { return true; }

void be(struct char_data *who, const ubyte *levels)
{
    int i;

    /* Whatever changes a level calls UpdateMaxLevel. */
    who->player.maxlevel = 0;
    for (i = 0; i <= MAX_LEVEL_IND; i++) {
	GET_LEVEL(who, i) = levels[i];
	if (levels[i] > who->player.maxlevel) who->player.maxlevel = levels[i];
    }
}

extern "C" int cpp_loss(const ubyte *own, const ubyte *theirs)
{
    ANYBODY(who);
    ANYBODY(whom);
    extern struct room_data any_room;
    extern struct room_direction_data any_exit;
    extern struct descriptor_data any_link;

    be(who, own);
    be(whom, theirs);
    who->desc = &any_link;
    GET_HIT(who) = 1;
    who->specials.mob_act = 0;
    AFF_FLAGS(who) = 0;
    who->specials.binded_by = 0;
    who->specials.ridden_by = 0;
    who->specials.fighting = whom;
    GET_POS(who) = POSITION_FIGHTING;
    any_room.room_flags = 0;
    any_room.dir_option[0] = &any_exit;
    any_exit.exit_info = 0;
    lost = 0;
    do_flee(who, 0, 0);
    return lost;
}
