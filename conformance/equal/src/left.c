// EVERY int dam: ((int)(dam*.05)) = dam / 20
// EVERY int dam: ((int)(dam*.5)) = dam / 2
// WRONG one_hit_point_more_there_is_noticed: s/< ?101\)/<102)/
#include <limits.h>
#include "../untold.h"
/* These two of the server's are not asked: nobody rides here. */
#define RideCheck cpp_ride_check
#define FallOffMount cpp_fall_off_mount
#include "utility.c"
#undef RideCheck
#undef FallOffMount
#include "multiclass.c"
#define log_msg(...) untold()
#include "fight.c"

/* What the function asks of others. */
int cpp_most_hit_points, cpp_most_movement;
int hit_limit(struct char_data *ch) { return cpp_most_hit_points; }
int move_limit(struct char_data *ch) { return cpp_most_movement; }
int number(int from, int to) { return from; }

/* Where they are: a room of any kind, or none. */
struct cpp_place { bool is_there; signed char sector; } cpp_place;
struct room_data *real_roomp(room_num room)
{
    extern struct room_data anybody_room;

    anybody_room.sector_type = cpp_place.sector;
    return cpp_place.is_there ? &anybody_room : 0;
}

/* How much of it wears what they have on. */
int cpp_wears;
void DamageStuff(struct char_data *v, int type, int dam) { cpp_wears = dam; }

/* What it does besides, and what it does with a mount or something that saves a life. */
void send_to_char(const char *messg, struct char_data *ch) {}
void stop_follower(struct char_data *ch) {}
void affect_from_char(struct char_data *ch, short skill) {}
bool affected_by_spell(struct char_data *ch, short skill) { return false; }
int RideCheck(struct char_data *ch, int mod) { return 1; }
void FallOffMount(struct char_data *ch, struct char_data *h) {}
void Dismount(struct char_data *ch, struct char_data *h, int pos) {}
struct char_data *charm_master(struct char_data *ch) { return ch; }
bool mob_wait_state(struct char_data *ch, int cycle) { return true; }
struct obj_data *unequip_char(struct char_data *ch, int pos) { return 0; }
void MakeScrap(struct char_data *ch, struct obj_data *obj, int type) {}
void char_from_room(struct char_data *ch) {}
void char_to_room(struct char_data *ch, room_num room) {}
void do_look(struct char_data *ch, char *argument, int cmd) {}

struct cpp_striker {
    int hit_points, most_hit_points, most_movement;
    short movement;
    bool is_monster, has_weapon;
    unsigned char level;
    short on[MAX_OBJ_AFFECT];
    int by[MAX_OBJ_AFFECT];
};

struct cpp_target {
    unsigned resistant, immune, susceptible;
    bool sanctuary, tolerance, is_player;
    struct cpp_place place;
};

struct cpp_left { int lost, wears; };

extern "C" void cpp_left_of(int damage, int type, const struct cpp_striker *by, const struct cpp_target *to,
			    struct cpp_left *left)
{
    ANYBODY(striker);
    ANYBODY(struck);
    extern struct obj_data anybody_weapon;
    /* Someone's line is looked at only behind other calls, so the cut has to be told of it. */
    (void) sizeof(struct descriptor_data);
    buf[0] = 0;

    GET_HIT(striker) = by->hit_points;
    GET_MOVE(striker) = by->movement;
    cpp_most_hit_points = by->most_hit_points;
    cpp_most_movement = by->most_movement;
    if (by->is_monster)
	SET_BIT(striker->specials.mob_act, ACT_ISNPC);
    else
	REMOVE_BIT(striker->specials.mob_act, ACT_ISNPC);
    striker->player.maxlevel = by->level;
    striker->equipment[WIELD] = by->has_weapon ? &anybody_weapon : 0;
    for (int i = 0; i < MAX_OBJ_AFFECT; i++) {
	anybody_weapon.affected[i].location = by->on[i];
	anybody_weapon.affected[i].modifier = by->by[i];
    }

    struck->immune = to->resistant;
    struck->M_immune = to->immune;
    struck->susc = to->susceptible;
    if (to->sanctuary)
	SET_BIT(AFF_FLAGS(struck), AFF_SANCTUARY);
    else
	REMOVE_BIT(AFF_FLAGS(struck), AFF_SANCTUARY);
    if (to->tolerance)
	SET_BIT(AFF2_FLAGS(struck), AFF2_TOLERANCE);
    else
	REMOVE_BIT(AFF2_FLAGS(struck), AFF2_TOLERANCE);
    if (to->is_player)
	REMOVE_BIT(struck->specials.mob_act, ACT_ISNPC);
    else {
	SET_BIT(struck->specials.mob_act, ACT_ISNPC);
	REMOVE_BIT(struck->specials.mob_act, ACT_POLYSELF);
    }
    cpp_place = to->place;
    REMOVE_BIT(AFF_FLAGS(struck), AFF_LIFE_PROT);
    MOUNTED(struck) = 0;
    RIDDEN(struck) = 0;

    left->lost = DamageTrivia(striker, struck, damage, type);
    left->wears = cpp_wears;
}
