/* The emperor who hands out the ring of the hero, the ring itself, and the wraith who fetches it, in a small land. telling.c, which has land.h
 * and writes down what happens, hands what the files before this one do not know to hero_obey().
 *
 *   of_kind I KIND        after "shops", which forgets all things that are there: there is this item, one of those
 *                         with this number, which the files describe, or with -1 of no kind
 *   offer AVATAR C COMMAND TEXT
 *                         The same for Mallune's avatar
 *   teachers N C... N KIND LIMIT...
 *                         after "shops", the masters and the limits of the zone
 *   lesson MASTER C COMMAND TEXT
 *                         C gives or lists here. With 0 the teacher takes a turn
 *   request MASTER        the table index, or -1 if the list has no items
 *   remembers WRAITH      1 if it has kept its record, 0 otherwise
 *   trained C             what has changed about C, followed by one random draw
 *   ring EMPEROR C COMMAND TEXT
 *                         C types the command with this number and TEXT after it, where the emperor is, who is this
 *                         character, or with -1 where a ring is: what happens. "served" says whether it was taken
 *   wraith C              a turn of the wraith, who is this character: what happens, and "served" says whether that was
 *                         all of its turn
 *   bar C G COMMAND       G hears C walk, "served" says whether the guard stopped them
 *   saddle                [for each character [mount, rider]], -1 if there is none
 *   torment M C COMMAND   whether the Tormentor M stops C on this command
 *   whereabouts           [for each character [room, position]]. The first room is 0, and in none is somebody at -1
 *   powers                [for each character [hit points, mana, movement, experience]] */

#include "vnum.h"

SPECIAL(mob_hero_ring);
SPECIAL(obj_hero_ring);
SPECIAL(herohunter);

static void of_kind(void)
{
    struct obj_data *obj = what[number()];
    int kind = number();

    array_insert(&object_list, obj);
    if (kind < 0) return;
    kind = real_object(kind);
    obj_index[kind].number++;
    obj->item_number = obj->counted = kind;
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool hero_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "of_kind")) {
        of_kind();
        puts("done");
    } else if (!strcmp(kind, "offer")) {
        struct char_data *avatar = who[number()];
        struct char_data *giver = who[number()];
        int command = number();
        char *argument = text();
        served = avatar_mallune(avatar, giver, command, argument, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "teachers")) {
        int n = number();
        while (n-- > 0) {
            int m = number();
            mob_index[who[m]->nr].func = dungeon_master;
        }
        n = number();
        while (n-- > 0) {
            int k = real_object(number());
            if (k < 0) exit(5);
            obj_index[k].limit = number();
        }
        puts("done");
    } else if (!strcmp(kind, "lesson")) {
        struct char_data *teacher = who[number()];
        struct char_data *pupil = who[number()];
        int command = number();
        char *argument = text();
        MOBTrigger = TRUE;
        served = dungeon_master(teacher, pupil, command, argument,
                                command ? SPEC_CMD : SPEC_IDLE) != 0;
        tell();
    } else if (!strcmp(kind, "request")) {
        int i = number();
        if (i < 0 || i >= characters || who[i]->nr < 0 ||
            mob_index[who[i]->nr].func != dungeon_master ||
            who[i]->act_ptr < -1 || who[i]->act_ptr > top_of_objt) exit(5);
        printf("%ld\n", who[i]->act_ptr);
    } else if (!strcmp(kind, "remembers")) {
        int i = number();
        if (i < 0 || i >= characters) exit(5);
        printf("%d\n", who[i]->act_ptr != 0);
    } else if (!strcmp(kind, "trained")) {
        struct char_data *pupil = who[number()];
        struct char_ability_data *is = &pupil->abilities;
        printf("[%lld,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d]\n",
               (long long)GET_EXP(pupil), GET_GOLD(pupil), pupil->points.max_mana, pupil->points.max_hit,
               is->str, is->str_add, is->intel, is->wis, is->dex, is->con,
               GET_COND(pupil, 0), GET_COND(pupil, 1), GET_COND(pupil, 2), number(1, 10000000));
    } else if (!strcmp(kind, "ring")) {
        int emperor = number();
        struct char_data *ch = who[number()];
        int command = number();
        char *argument = text();
        /* Also for one that the emperor makes. */
        obj_index[real_object(HERO_RING)].func = obj_hero_ring;
        served = emperor < 0 ? obj_hero_ring(0, ch, command, argument, SPEC_CMD) != 0
                             : mob_hero_ring(who[emperor], ch, command, argument, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "wraith")) {
        struct char_data *wraith = who[number()];
        served = herohunter(wraith, wraith, 0, no_text, SPEC_IDLE) != 0;
        tell();
    } else if (!strcmp(kind, "bar")) {
        struct char_data *ch = who[number()];
        struct char_data *guard = who[number()];
        served = blocker(guard, ch, number(), no_text, SPEC_CMD) != 0;
        tell();
    } else if (!strcmp(kind, "saddle")) {
        putchar('[');
        for (int c = 0; c < characters; c++)
            printf(c ? ",[%d,%d]" : "[%d,%d]", character(MOUNTED(who[c])), character(RIDDEN(who[c])));
        puts("]");
    } else if (!strcmp(kind, "torment")) {
        struct char_data *owner = who[number()];
        struct char_data *ch = who[number()];
        printf("%d\n", tormentor(owner, ch, number(), no_text, SPEC_CMD) != 0);
    } else if (!strcmp(kind, "whereabouts")) {
        putchar('[');
        for (int c = 0; c < characters; c++) {
            int room = who[c]->in_room;
            printf("%s[%d,%d]", c ? "," : "", room < 0 ? -1 : room - first_room, GET_POS(who[c]));
        }
        puts("]");
    } else if (!strcmp(kind, "powers")) {
        putchar('[');
        for (int c = 0; c < characters; c++)
            printf("%s[%d,%d,%d,%lld]", c ? "," : "", GET_HIT(who[c]), GET_MANA(who[c]), GET_MOVE(who[c]),
                   (long long)GET_EXP(who[c]));
        puts("]");
    } else return false;
    return true;
}
