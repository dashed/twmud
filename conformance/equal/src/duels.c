// WRONG ten_and_one_apart_there_is_noticed: s/>10 ?&&/>11 \&\&/g
/* This one is answered here. */
#define get_mob_var variable_of_utility
#include "utility.c"
#undef get_mob_var
#include "db.utility.c"
#include "guilds.c"
#include "multiclass.c"
#include "act.offensive.c"

/* One of those of whom the rules may ask. */
struct person {
    long body;
    bool is_in_shape, follows, has_team;
    ubyte trust;
    long team;
    /* What follows, `tell` says. */
    int guild;
    ubyte level;
    bool has_agreed, is_killer;
};

struct attack {
    struct person one, leader, other;
    int duels, active[MAXGUILDS];
    bool has_room, is_in_arena;
};

struct attack *asked;
struct char_data *asked_who;
int PKILLABLE;

extern "C" int abs(int number) throw()
{
    return number < 0 ? -number : number;
}

struct room_data *real_roomp(room_num virt)
{
    extern struct room_data any_room;

    return asked->has_room && virt == asked_who->in_room ? &any_room : NULL;
}

Variable *get_mob_var(struct char_data *ch, char *name)
{
    extern struct char_data anybody_one, anybody_other;
    extern struct Variable any_variable[2];

    if (name[0] != 'c' || name[4] != 't') return NULL;
    if (ch == &anybody_one && asked->one.has_team) return &any_variable[0];
    if (ch == &anybody_other && asked->other.has_team) return &any_variable[1];
    return NULL;
}

void tell(struct char_data *ch, struct person *is)
{
    is->guild = ch->player.guildinfo.inguild();
    is->level = GetMaxLevel(ch);
    is->has_agreed = IS_SET(ch->player.pkillinfo.flags, CAN_PKILL) != 0;
    is->is_killer = IS_SET(ch->specials.flags, PLR_PKILLER) != 0;
}

/* In another shape, that is another body: the one that is in the room. */
struct char_data *body_of(struct char_data *own, struct person *is, struct char_data *shape)
{
    own->specials.mob_act = is->body;
    own->orig = NULL;
    if (!is->is_in_shape) return own;
    shape->specials.mob_act = ACT_ISNPC | ACT_POLYSELF;
    shape->orig = own;
    return shape;
}

extern "C" int cpp_can_pkill(struct attack *is)
{
    ANYBODY(one);
    ANYBODY(ones_shape);
    ANYBODY(leader);
    ANYBODY(other);
    ANYBODY(others_shape);
    extern struct room_data any_room;
    extern struct Variable any_variable[2];
    struct char_data *who = body_of(one, &is->one, ones_shape);
    struct char_data *whom = body_of(other, &is->other, others_shape);
    int i;

    for (i = 0; i < MAXGUILDS; i++)
	guilds[i].guildflags = is->active[i];
    leader->specials.mob_act = is->leader.body;
    if (IS_NPC(one)) one->master = is->one.follows ? leader : NULL;
    who->player.trust = is->one.trust;
    any_variable[0].type = any_variable[1].type = 0;
    any_variable[0].data = &is->one.team;
    any_variable[1].data = &is->other.team;
    PKILLABLE = is->duels;
    asked = is;
    asked_who = who;
    tell(one, &is->one);
    tell(leader, &is->leader);
    tell(other, &is->other);
    is->is_in_arena = is->has_room && IS_SET(any_room.room_flags, ARENA);

    return can_pkill(who, whom);
}
