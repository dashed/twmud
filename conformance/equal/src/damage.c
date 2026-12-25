// EVERY int dam: ((int)(dam*.05)) = dam / 20
// EVERY int dam: ((int)(dam*.5)) = dam / 2
// WRONG a_ward_forgotten_there_is_noticed: s/^( if\(.*affected_by\[1\].*)0x00000008/\10/
// WRONG a_wrong_number_in_the_water_is_noticed: s/dam \*= 2;/dam *= 3;/
// WRONG a_skin_too_strong_there_is_noticed: s/total > Immunity/total > Immunity + 1/
#include <limits.h>
#include "fight.c"
#include "utility.c"
#include "multiclass.c"

/* What somebody is safe from. */
struct cpp_immunity { unsigned resistant, immune, susceptible; };

static void guard(struct char_data *who, bool sanctuary, bool tolerance,
		  const struct cpp_immunity *to)
{
    if (sanctuary)
	SET_BIT(AFF_FLAGS(who), AFF_SANCTUARY);
    else
	REMOVE_BIT(AFF_FLAGS(who), AFF_SANCTUARY);
    if (tolerance)
	SET_BIT(AFF2_FLAGS(who), AFF2_TOLERANCE);
    else
	REMOVE_BIT(AFF2_FLAGS(who), AFF2_TOLERANCE);
    who->immune = to->resistant;
    who->M_immune = to->immune;
    who->susc = to->susceptible;
}

extern "C" int cpp_shield(bool sanctuary, bool tolerance, const struct cpp_immunity *to, int damage,
			  int kind)
{
    ANYBODY(struck);

    guard(struck, sanctuary, tolerance, to);
    return DamApplyProt(struck, damage, kind);
}

/* Where they are: a room of any kind, or none. */
struct cpp_place { bool is_there; signed char sector; } cpp_place;
struct room_data *real_roomp(room_num room)
{
    extern struct room_data anybody_room;

    anybody_room.sector_type = cpp_place.sector;
    return cpp_place.is_there ? &anybody_room : 0;
}

extern "C" int cpp_arrives(const struct cpp_immunity *to, const struct cpp_place *place, int type,
			   int damage)
{
    ANYBODY(struck);

    guard(struck, false, false, to);
    cpp_place = *place;
    return PreProcDam(struck, type, damage);
}

extern "C" int cpp_skin(unsigned immune, int type, bool is_monster, unsigned char level,
			bool has_weapon, const short *on, const int *by, int damage)
{
    ANYBODY(striker);
    ANYBODY(struck);
    extern struct obj_data anybody_weapon;

    struck->M_immune = immune;
    if (is_monster)
	SET_BIT(striker->specials.mob_act, ACT_ISNPC);
    else
	REMOVE_BIT(striker->specials.mob_act, ACT_ISNPC);
    striker->player.maxlevel = level;
    striker->equipment[WIELD] = has_weapon ? &anybody_weapon : 0;
    for (int i = 0; i < MAX_OBJ_AFFECT; i++) {
	anybody_weapon.affected[i].location = on[i];
	anybody_weapon.affected[i].modifier = by[i];
    }
    return WeaponCheck(striker, struck, type, damage);
}
