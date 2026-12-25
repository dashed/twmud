// WRONG a_level_too_far_there_is_noticed: s/GetMaxLevel\(o\) - 30/GetMaxLevel(o) - 29/
// WRONG a_light_for_both_there_is_noticed: s/(is_lit\(real_roomp\()o->in_room/\1s->in_room/g
// WRONG a_room_seen_asleep_there_is_noticed: /^static int sees_room/,/^}/s/position\) <= ?4/position) <= 3/
#include "utility.c"
#include "multiclass.c"
#include "gmcp.c"

/* All that the two functions look at of somebody, and of the room that they are in. */
struct eyes {
    unsigned long flags, affected;
    long room_flags;
    int commands, chosen, sees_unseen;
    ush_int classes;
    byte trust;
    char unseen_below;
    byte position, is_night;
    bool is_somewhere, is_lit;
    ubyte level;
    ubyte levels[MAX_LEVEL_IND + 1];
};

/* Two people in two rooms, or in none. */
struct room_data rooms[2];
bool lit[2];

struct room_data *real_roomp(room_num virt) { return virt < 0 ? 0 : &rooms[virt]; }
int is_lit(struct room_data *room) { return lit[room - rooms]; }

void looks_like(struct char_data *who, const struct eyes *is, int room)
{
    int i;

    who->specials.mob_act = is->flags;
    AFF_FLAGS(who) = is->affected;
    who->specials.flags = is->chosen;
    who->specials.see_invis_level = is->sees_unseen;
    who->player.godinfo.cmdset = is->commands;
    who->player.clss = is->classes;
    who->player.trust = is->trust;
    who->player.maxlevel = is->level;
    who->invis_level = is->unseen_below;
    GET_POS(who) = is->position;
    who->in_room = is->is_somewhere ? room : NOWHERE;
    for (i = 0; i <= MAX_LEVEL_IND; i++)
	GET_LEVEL(who, i) = is->levels[i];
    rooms[room].room_flags = is->room_flags;
    rooms[room].dark = is->is_night;
    lit[room] = is->is_lit;
}

extern "C" int cpp_sees(const struct eyes *own, const struct eyes *others)
{
    ANYBODY(who);
    ANYBODY(whom);

    looks_like(who, own, 0);
    looks_like(whom, others, 1);
    return CAN_SEE(who, whom);
}

extern "C" int cpp_sees_item(const struct eyes *own, unsigned long flags)
{
    ANYBODY(who);
    extern struct obj_data any_thing;

    looks_like(who, own, 0);
    any_thing.obj_flags.extra_flags = flags;
    return CAN_SEE_OBJ(who, &any_thing);
}

extern "C" int cpp_sees_room(const struct eyes *own)
{
    ANYBODY(who);

    looks_like(who, own, 0);
    return sees_room(who, &rooms[0]);
}
