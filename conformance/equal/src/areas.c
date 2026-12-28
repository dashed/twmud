// PART area-clock.part: modify.c /^enum edit_clock /,/^}$/
// PART area-door.part: act.wizard.c /if (room->dir_option\[j\]->exit_info) {$/,/Zwrite(fp, cmd, 0, arg1, arg2, arg3, room->name);$/
// PART area-bits.part: utility.c /^            fprintf(fp, .*exit->exit_info /,/^                    exit->key, exit->to_room);$/
// PART area-text.part: db.world.c /^     const char mark\[\] = /,/^       fwrite(desc, 1, keep, fp);$/
// WRONG a_range_one_too_short_there_is_noticed both_ends_of_an_area_belong_to_it: s/first <= last/first < last/
// WRONG a_lock_left_out_there_is_noticed the_state_and_the_saved_bits_of_each_door: s/arg3 = 2/arg3 = 1/
// WRONG too_little_room_for_the_comment_there_is_noticed a_comment_fills_only_the_rest_of_the_line: s/prefix = n/prefix = 1 + n/
// WRONG a_missing_count_forgiven_there_is_noticed a_builder_types_the_same_clock: s/!given/false/
#include <limits.h>
#include "config.h"
#include <stdio.h>
#include <time.h>
#include <stdlib.h>
#include <string.h>
#include "structs.h"
#include "utils.h"
#include "db.h"

extern "C" bool cpp_area(long first, long last)
{
    return builder_range(first, last);
}

/* The exit and its room exist. Observe whether a D command is written
   and which door state it contains. */
#define Zwrite(fp, cmd, after, room, dir, state, name) return (state)
extern "C" int cpp_planned_exit(short flags)
{
    extern struct room_data any_room;
    extern struct room_direction_data any_exit;
    struct room_data *room = &any_room;
    int i = 0, j = 0, arg1, arg2, arg3;
    char cmd;
    any_exit.exit_info = flags;
    room->dir_option[j] = &any_exit;
#include "area-door.part"
    }
    return -1;
}
#undef Zwrite

#define fprintf(file, fmt, flags, key, to) return (flags)
extern "C" int cpp_written_exit(short flags)
{
    extern struct room_direction_data any_exit;
    struct room_direction_data *exit = &any_exit;
    exit->exit_info = flags;
#include "area-bits.part"
}
#undef fprintf

/* The two lengths that fprintf and strcspn have already measured.
   Observe only the number of bytes given to fwrite. */
#define strcspn(text, ends) length
#define fputs(mark, fp) ((void)0)
#define fwrite(desc, size, bytes, fp) return (bytes)
extern "C" unsigned long cpp_comment(int n, unsigned long length)
{
#include "area-text.part"
    }
    return 0;
}

#include "area-clock.part"

/* A negative answer is the error that the god reads. */
extern "C" int cpp_builder_clock(long time, long target, long flags, bool given, long count)
{
    enum edit_clock why = checked_clock(time, target, flags, given, &count);
    return why == CLOCK_READY ? (int)count : (int)why;
}
