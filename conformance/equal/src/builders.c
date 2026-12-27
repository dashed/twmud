// PART creation.part: act.wizard.c /^#define CREATE_MAX_ROOMS /,/^}$/
// PART exits.part: act.wizard.c /^     iTop = MIN(zone_table/,/^     for (iCount = iBot;/
// PART asked-reset.part: act.wizard.c /^  if (z == -1)$/,/"The zone is now loaded and reset/
// PART may-sweep.part: db.world.c /^int zone_can_swap(int zone)$/,/^}[[:space:]]*$/
// PART swept-room.part: db.world.c /^static bool swept_room(/,/^}$/
// WRONG a_range_one_too_short_there_is_noticed room_creation_checks_both_ends: s/last - first >=/last - first >/
// WRONG the_last_exit_missing_there_is_noticed a_zone_includes_its_last_room: s/iCount <= iTop/iCount < iTop/
// WRONG the_last_zone_missing_there_is_noticed resets_go_in_order: s/i <= top_of_zone_table/i < top_of_zone_table/
// WRONG a_second_sweep_there_is_noticed only_an_open_empty_zone_can_be_swept: s/!zone_table\[zone\].swapped/1/
// WRONG clearing_the_other_zone_there_is_noticed a_sweep_takes_only_its_rooms: s/here == zone/here != zone/
/* zone_can_swap asserts that its argument is a zone. Here the only index is 0. */
#define NDEBUG
#include "config.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
#include <assert.h>
#include "structs.h"
#include "utils.h"
#include "db.h"

#include "creation.part"
extern "C" int cpp_create(long first, long last)
{
    return checked_rooms(first, last);
}

struct zone_data *zone_table;
int top_of_zone_table;

extern "C" void cpp_exit(bool previous, long before, long last, long pick, int *seen)
{
    extern struct zone_data a_table[2];
    room_num iTop, iBot, iCount, iZone = previous ? 1 : 0;
    zone_table = a_table;
    zone_table[0].top = before;
    zone_table[iZone].top = last;
    *seen = 0;
#include "exits.part"
    {
        if (iCount == pick) ++*seen;
    }
}

/* Up to five zones. Each call appends a nonzero digit. A refusal has no calls. */
#define reset_zone(number, init) (*seen = *seen * 10 + (number) + 1)
#define send_to_char(message, who) (*answer = (message)[2] == 'e')
extern "C" void cpp_resets(long z, int last, int *seen, bool *answer)
{
    int i;
    *seen = 0;
    *answer = false;
    top_of_zone_table = last;
#include "asked-reset.part"
}
#undef send_to_char
#undef reset_zone

bool empty_here, has_void_here;
int is_empty(int zone) { return empty_here; }
#define real_roomp(nr) ((nr) == 0 && has_void_here)
#include "may-sweep.part"
#undef real_roomp

extern "C" bool cpp_sweep(bool can, bool asleep, bool empty, int mode, bool has_void)
{
    extern struct zone_data a_table[2];
    zone_table = a_table;
    top_of_zone_table = 0;
    zone_table[0].can_swap = can;
    zone_table[0].swapped = asleep;
    zone_table[0].reset_mode = mode;
    empty_here = empty;
    has_void_here = has_void;
    return zone_can_swap(0);
}

#include "swept-room.part"
extern "C" bool cpp_swept_room(long number, int here, int zone, long last)
{
    return swept_room(number, here, zone, last);
}
