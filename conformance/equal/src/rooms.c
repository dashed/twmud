// PART two-clocks.part: db.relate.c /^#if !MOBS_TRIGGER_TELEPORT/,/^  }$/
// PART room-time.part: db.relate.c /^typedef struct *$/,/^} tele_event_t;/
// PART room-pulse.part: events.c /^int next_pulse(/,/^}/
// PART room-when.part: events.c /^event_t\* event_queue_pulse(/,/^}/
// WRONG using_time_for_the_count_there_is_noticed: s/next_pulse\(rp->tele_cnt\)/next_pulse(rp->tele_time)/
// WRONG a_slower_river_there_is_noticed: s/next_pulse\(rp->river_speed\)/next_pulse(rp->river_speed + 1)/
#include "config.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>
#include <time.h>
#include "structs.h"
#include "utils.h"
#include "events.h"
#include "room-time.part"

int pulse;
enum { slots_in_hour = PULSE_PER_MUD_HOUR };
list_head pulse_events[slots_in_hour];

struct clock_times {
    int calls, teleport, river;
    bool water_first;
};

struct clock_times *seen;
tele_event_t timers[2];

static int tele_event_proc(event_t *timer, long now) { return 0; }
static int river_event_proc(event_t *timer, long now) { return 1; }

static event_t *queue_event(list_head *list, event_t *timer,
                            long when, event_func proc, char *tag)
{
    int slot = seen->calls++;
    if (slot < 0 || slot > 1 || timer != &timers[slot].event ||
        timers[slot].room != 1 || list != &pulse_events[when])
        seen->calls += 2;
    if (proc == tele_event_proc && tag[0] == 't') {
        seen->teleport = when;
        if (!slot) seen->water_first = tele_event_proc(timer, when);
    } else if (proc == river_event_proc && tag[0] == 'r') {
        seen->river = when;
        if (!slot) seen->water_first = river_event_proc(timer, when);
    } else seen->calls += 2;
    return timer;
}

#include "room-pulse.part"
#include "room-when.part"

/* Two places for these two requests. Only the first letter of each tag matters here. */
#undef CREATE
#define CREATE(p, type, count) (p) = &timers[issued++]
#undef sprintf
#define sprintf(out, pattern, number) (out)[0] = (pattern)[0]

extern "C" void cpp_room_clocks(int now, bool monster, bool shape,
                                sbyte sector, sbyte speed, sbyte time, sbyte count,
                                sbyte mask, struct clock_times *answer)
{
    ANYBODY(ch);
    extern struct room_data any_room;
    struct room_data *rp = &any_room;
    room_num room = 1;
    char buf[1];
    int issued = 0;
    ch->specials.mob_act = (monster ? ACT_ISNPC : 0) | (shape ? ACT_POLYSELF : 0);
    rp->tele_event = rp->river_event = 0;
    rp->sector_type = sector;
    rp->river_speed = speed;
    rp->tele_time = time;
    rp->tele_cnt = count;
    rp->tele_mask = mask;
    pulse = now;
    seen = answer;
    seen->calls = 0;
    seen->teleport = seen->river = -1;
    seen->water_first = false;
#include "two-clocks.part"
    if (issued != seen->calls ||
        ((rp->tele_event != 0) != (seen->teleport >= 0)) ||
        ((rp->river_event != 0) != (seen->river >= 0)))
        seen->calls = -1;
}
