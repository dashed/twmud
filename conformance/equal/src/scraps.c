// WRONG one_wrong_throw_there_is_noticed: s/\{3, *1, *1, *1, *6 *\}/{4, 1, 1, 1, 6}/
// WRONG a_slash_too_weak_there_is_noticed: s/dam > 30/dam > 29/
// WRONG another_die_there_is_noticed: s/num <= 1/num <= 2/
#include "../untold.h"
/* Another one is in scrap.c. */
#define buf buf_of_utility
#include "utility.c"
#undef buf
#include "constants.c"
#include "db.h"
#include "events.h"
#define log_msg(...) untold()
/* There are no scraps here. */
#define make_object(...) 0
#define event_queue_pulse(...) 0
#undef CREATE
#define CREATE(...)
/* What they read of a thing ends with what it was. */
const char *cpp_was;
#undef sprintf
#define sprintf(to, ...) (cpp_was = (__VA_ARGS__), untold())
#define DRAWS 2
#include "../chance.h"
/* The C cut needs the default argument from db.h spelled out. */
#define obj_to_room(what, where) obj_to_room(what, where, NOWHERE)
#include "scrap.c"
#undef obj_to_room

/* What the functions ask of others. */
int PKILLABLE;
struct room_data *real_roomp(room_num virt) { return 0; }

/* What has to be taken off breaks. */
int cpp_taken;
struct obj_data *unequip_char(struct char_data *ch, int pos)
{
    cpp_taken |= 1 << pos;
    return 0;
}

/* Nobody comes here, as nothing is given to MakeScrap. */
void obj_from_obj(struct obj_data *obj) {}
void obj_to_char(struct obj_data *object, struct char_data *ch) {}
void obj_from_char(struct obj_data *object) {}
void obj_to_room(struct obj_data *object, room_num room, room_num fallback) {}
void extract_obj(struct obj_data *obj) {}
void send_to_char(const char *messg, struct char_data *ch) {}
sstring_t *ss_make(const char *text) { return 0; }
void ss_free(sstring_t *ss) {}

/* What breaks somebody's things: by which of FIRE_DAMAGE and the others, and where they wear them. They
 * have the same in each place, and it breaks at once. */
struct suffers {
    int by, at;
};

extern "C" struct suffers cpp_suffers(int type, int dam, struct chance *draws)
{
    ANYBODY(who);
    extern struct obj_data any_thing;
    struct suffers said;
    int i;

    drawn = draws;
    PKILLABLE = 0;
    any_thing.obj_flags.type_flag = ITEM_OTHER;
    any_thing.obj_flags.extra_flags = ITEM_BRITTLE;
    any_thing.short_description = 0;
    any_thing.item_number = 0;
    for (i = 0; i < MAX_WEAR; i++)
	who->equipment[i] = &any_thing;
    who->carrying = 0;
    cpp_was = 0;
    cpp_taken = 0;
    DamageStuff(who, type, dam);
    said.by = 0;
    for (i = 0; i < 5; i++)
	if (cpp_was == ItemDamType[i]) said.by = i + 1;
    said.at = cpp_taken;
    return said;
}

struct obj_data *a_thing(int kind, unsigned long flags, const short *on, const long *by)
{
    extern struct obj_data any_thing;
    int i;

    any_thing.obj_flags.type_flag = kind;
    any_thing.obj_flags.extra_flags = flags;
    for (i = 0; i < MAX_OBJ_AFFECT; i++) {
	any_thing.affected[i].location = on[i];
	any_thing.affected[i].modifier = by[i];
    }
    return &any_thing;
}

extern "C" int cpp_withstands(int kind, unsigned long flags, const short *on, const long *by, int dam_type,
			      struct chance *draws)
{
    drawn = draws;
    return ItemSave(a_thing(kind, flags, on, by), dam_type);
}
