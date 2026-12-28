/* What only `stat` shows of somebody or something. telling.c includes this.
 *
 *   kinds FUNC KIND...           for each character the number of their kind in the table, from 0 on, or -1
 *                                for a player, who has place 0 as in the game. Each has the number behind it.
 *                                FUNC: whether the only kind of thing has a special procedure
 *   learner C RULE PRACTICES DELETED FILE ROLE
 *                                the rule by which their hit points grow, how often they can practice, the
 *                                DELETE, PROTECT and HOUSED of a player, the version of their file, and what
 *                                they are in their guild
 *   lasts C TYPE LEFT PLACE MORE FLAGS MANA CASTER BONUS
 *                                affect_to_char. CASTER is -1 for none
 *   wears N WHERE HOURS DURABILITY ENCUMBRANCE
 *                                the ITEM_WEAR_* of a thing, and for how long it is there
 *   ground ROOM FUNC TIME MASK   whether the room has a special procedure, and how it sends on who stays there
 *   key ROOM WAY KEY             what opens the door there
 *   notes C                     variables a program left with C
 */

#include "varfunc.h"

static int stat_nothing(void *, struct char_data *, int, char *, int) { return 0; }

/* Whoever has a special procedure is of the first kind before: see telling.c. */
static void stat_kinds(void)
{
    obj_index[0].func = number() ? stat_nothing : 0;
    for (int c = 0; c < characters; c++) {
        int kind = number();
        if (kind >= 0) {
            mob_index[kind].virt = 1 + kind;
            mob_index[kind].func = who[c]->nr ? 0 : stat_nothing;
        }
        who[c]->nr = kind < 0 ? 0 : kind;
    }
}

static void stat_learner(void)
{
    struct char_data *ch = who[number()];
    ch->player.hpsystem = number();
    ch->specials.spells_to_learn = number();
    ch->delete_flag = number();
    ch->file_version = number();
    ch->player.guildinfo.guildflags = number();
    /* A monster has no title, and nobody a long description but a monster. */
    if (IS_NPC(ch)) ch->player.title = 0;
    UpdateMinLevel(ch);
}

static void stat_lasts(void)
{
    struct char_data *ch = who[number()];
    struct affected_type af;
    memset(&af, 0, sizeof af);
    af.type = number();
    af.duration = number();
    af.location = number();
    af.modifier = number();
    af.bitvector = number();
    af.mana_cost = number();
    int caster = number();
    af.caster = caster < 0 ? 0 : who[caster];
    af.save_bonus = number();
    affect_to_char(ch, &af);
}

static void notes_on(struct char_data *ch)
{
    static Variable notes[9];
    static const char *names[] = {
        "empty", "distance", "colour", "who", "where", "what", "missing",
        "missingitem", "missingroom"
    };
    notes[0].SetDataNull();
    notes[1].SetData(-19L);
    notes[2].SetData((char *)"a blue flag");
    notes[3].SetData(ch);
    notes[4].SetData(room_db[first_room]);
    notes[5].SetData(what[0]);
    notes[6].SetData((char_data *)0);
    notes[7].SetData((obj_data *)0);
    notes[8].SetData((room_data *)0);
    for (int i = 0; i < 9; ++i) {
        notes[i].SetName((char *)names[i]);
        notes[i].next = ch->player.vars;
        ch->player.vars = &notes[i];
    }
}

static bool stat_obey(char *kind)
{
    if (!strcmp(kind, "kinds")) stat_kinds();
    else if (!strcmp(kind, "learner")) stat_learner();
    else if (!strcmp(kind, "notes")) notes_on(who[number()]);
    else if (!strcmp(kind, "lasts")) stat_lasts();
    else if (!strcmp(kind, "wears")) {
        struct obj_flag_data *is = &what[number()]->obj_flags;
        is->wear_flags = number();
        is->timer = number();
        is->durability = number();
        is->encumbrance = number();
    } else if (!strcmp(kind, "ground")) {
        struct room_data *rp = room_db[first_room + number()];
        rp->funct = number() ? stat_nothing : 0;
        rp->tele_time = number();
        rp->tele_mask = number();
    } else if (!strcmp(kind, "key")) {
        struct room_data *rp = room_db[first_room + number()];
        int way = number();
        rp->dir_option[way]->key = number();
    } else return false;
    puts("done");
    return true;
}
