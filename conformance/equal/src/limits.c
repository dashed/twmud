// PART limit-percent.part: utility.c /^int percent(void)/,/^}/
// PART limit-mobs.part: db.world.c /case 'M':.*read a mobile/,/char_to_room(mob, master->in_room);/
// WRONG a_key_at_the_limit_there_is_noticed an_item_stays_after_the_same_draws: s/number < most/number <= most/g
// WRONG a_better_chance_there_is_noticed an_item_stays_after_the_same_draws: s/percent\(\) < chance/percent() <= chance/g
// WRONG another_monster_there_is_noticed a_zone_tries_for_the_same_monster_and_follower: s/number < command\.arg2/number <= command.arg2/g
#define DRAWS 1
#include "../chance.h"
#include "db.object.c"
#include "limit-percent.part"

/* An object has just been made. There is one kind in the table and this is it. */
extern "C" bool cpp_item_limit(int most, int count, bool first, signed char kind,
                               long level, struct chance *draws)
{
    extern struct index_data anybody_items[1];
    extern struct obj_data anybody_item;
    obj_index = anybody_items;
    top_of_objt = 0;
    obj_index[0].number = count;
    anybody_item.obj_flags.level = level;
    anybody_item.obj_flags.type_flag = kind;
    drawn = draws;
    return UnderLimit(0, most, first, anybody_item.obj_flags.level, anybody_item.obj_flags.type_flag);
}

/* Both monster commands, with a room and a leader. Stop at the attempt to make one. */
struct index_data *mob_index;
#define ZCMD command
#define real_roomp(room) true
#define make_mobile(n, mode) (calls += ((n) == 0 && (mode) == REAL) ? 1 : 2, (struct char_data*)0)
#define char_to_room(...) ((void)0)
#undef sprintf
#define sprintf(...) ((void)0)
#undef log_msg
#define log_msg(...) ((void)0)
extern "C" int cpp_monster_limit(int most, int count, bool follower)
{
    extern struct index_data anybody_mobs[1];
    ANYBODY(master);
    struct char_data *mob = 0;
    struct reset_com command;
    int calls = 0, zone = 0, last_cmd = 0;

    mob_index = anybody_mobs;
    mob_index[0].number = count;
    command.arg1 = 0;
    command.arg2 = most;
    command.arg3 = 0;
    switch (follower ? 'C' : 'M') {
#include "limit-mobs.part"
        }
        break;
    }
    return calls;
}
