/* The words that the server has for its flags and kinds, as `identify` and a god's `stat` show
 * them: this program is linked with the server's own objects (compile::driver) and has nothing in
 * it that knows a word.
 *
 *   flags WHICH BITS    what sprintbit makes of a field of a room, an exit, a character or an item
 *                       that has these bits, as `stat` hands it over
 *   given WHICH BITS    the same for the number that an item gives, which is wider
 *   kinds WHICH         what sprinttype makes of each number from -128 to 127, a line for each
 *   changes             of each from -32768 to 32767: what an item can change
 *
 * Answers to the last two end with an empty line. */

#define main server_main
#include "main.c"
#undef main

#include "constants.h"
#include "util_str.h"

static char text[MAX_STRING_LENGTH];

static void flags(const char *which, unsigned long bits)
{
    static struct room_data room;
    static struct room_direction_data way;
    static struct char_data who;
    static struct obj_data item;
    if (!strcmp(which, "room"))
        sprintbit((unsigned long)(room.room_flags = bits), room_bits, text);
    else if (!strcmp(which, "exit"))
        sprintbit((unsigned long)(way.exit_info = bits), exit_bits, text);
    else if (!strcmp(which, "monster"))
        sprintbit(who.specials.mob_act = bits, action_bits, text);
    else if (!strcmp(which, "classes"))
        sprintbit(who.player.clss = bits, pc_class_types, text);
    else if (!strcmp(which, "affected"))
        sprintbit(AFF_FLAGS(&who) = bits, affected_bits, text);
    else if (!strcmp(which, "more"))
        sprintbit(AFF2_FLAGS(&who) = bits, affected2_bits, text);
    else if (!strcmp(which, "immune"))
        sprintbit(who.immune = bits, immunity_names, text);
    else if (!strcmp(which, "wear"))
        sprintbit(item.obj_flags.wear_flags = bits, wear_bits, text);
    else if (!strcmp(which, "item")) {
        item.obj_flags.extra_flags = bits;
        /* So do_stat, spell_identify and the skill have it. */
        sprintbit(item.obj_flags.extra_flags, IS_PURE_ITEM(&item) ? extra_bits_pure : extra_bits,
                  text);
    } else
        abort();
}

static void given(const char *which, unsigned long bits)
{
    struct obj_affected_type change;
    change.modifier = bits;
    if (!strcmp(which, "affected")) sprintbit(change.modifier, affected_bits, text);
    else if (!strcmp(which, "more")) sprintbit(change.modifier, affected2_bits, text);
    else if (!strcmp(which, "immune")) sprintbit(change.modifier, immunity_names, text);
    else abort();
}

static void each(const char **words, int from, int to)
{
    for (int number = from; number <= to; number++) {
        sprinttype(number, words, text);
        puts(text);
    }
    putchar('\n');
}

int main(void)
{
    char what[16], which[16];
    unsigned long bits;
    while (scanf("%15s", what) == 1) {
        if (!strcmp(what, "changes"))
            each(apply_types, -32768, 32767);
        else if (!strcmp(what, "kinds") && scanf("%15s", which) == 1)
            each(!strcmp(which, "item") ? item_types : !strcmp(which, "sector") ? sector_types
                                                                               : position_types,
                 -128, 127);
        else if (scanf("%15s %lu", which, &bits) == 2) {
            if (!strcmp(what, "flags")) flags(which, bits);
            else given(which, bits);
            puts(text);
        }
        fflush(stdout);
    }
    return 0;
}
