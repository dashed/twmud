/* The world as the C++ server has it: this program is linked with the server's own objects
 * (compile::driver) and has nothing in it that reads a file of the world or draws a copy.
 *
 *   world [SEED...]
 *
 * In the folder that the server would run in, it calls what boot_db (db.c) calls for the world,
 * in the same order, and prints all that the server then holds. Players, saved corpses, resets,
 * help and messages are left out. Then, for each SEED, it has the server make copies of every
 * monster and item, with random numbers that follow from the seed.
 *
 * A line has a tab between its parts: a kind (room, mob, obj, zone, shop, ...), which one, the
 * name of a field, and the value. Text is as it is in memory, with \xNN for each byte that is
 * not printable ASCII and for the backslash. Numbers of monsters and items that the server
 * replaced with a place in a table are given both ways: as the file has them, before
 * renum_zone_table, and as the number that the place now has, or - for none. */

#define main server_main
#include "main.c"
#undef main

#include <stdint.h>

#include "handler.h"
#include "mobprog2.h"
#include "db.random.h"
#include "varfunc.h"
#include "proto.h"

#ifndef __THROW
#define __THROW
#endif

/* ---- What the server asks the C library, and a seed decides here ---- */

static uint64_t seed;
static long drawn; /* how often random() was asked */

/* SplitMix64, as conformance/src/world.rs has it too. */
long random(void) __THROW
{
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    drawn++;
    return (long)((z ^ (z >> 31)) >> 33);
}

/* init_mm (xrand.c) starts the other generator from the clock. */
int gettimeofday(struct timeval *now, void *) __THROW
{
    now->tv_sec = (time_t)(seed & 0x3fffffff);
    now->tv_usec = 0;
    return 0;
}

/* ---- Printing ---- */

static void text(const char *s)
{
    for (; s && *s; s++)
        if (*s >= ' ' && *s < 127 && *s != '\\')
            putchar(*s);
        else
            printf("\\x%02x", (unsigned char)*s);
}

static void letter(char c)
{
    const char s[2] = { c, 0 };
    text(s);
}

static const char *kind;
static long which;

static void start(const char *field)
{
    printf("%s\t%ld\t%s\t", kind, which, field);
}

static void number_of(const char *field, long long value)
{
    start(field);
    printf("%lld\n", value);
}

static void text_of(const char *field, const char *value)
{
    start(field);
    text(value);
    putchar('\n');
}

#define N(from, field) number_of(#field, (from)->field)
#define S(from, field) text_of(#field, (from)->field)
#define SS(from, field) text_of(#field, ss_data((from)->field))

/* Whether a struct holds anything that was not printed: `copy` is what is left of it when each
 * field that was printed has the value that it has in `fresh`. */
static void nothing_else(const void *copy, const void *fresh, size_t size)
{
    number_of("nothing_else", !memcmp(copy, fresh, size));
}

static void extra(const struct extra_descr_data *e)
{
    for (; e; e = e->next) {
        text_of("extra.keyword", e->keyword);
        text_of("extra.description", e->description);
    }
}

static void functions(const char *prefix, Function *f)
{
    char name[64];

    for (; f; f = f->next) {
        snprintf(name, sizeof(name), "%s.name", prefix);
        text_of(name, f->name);
        snprintf(name, sizeof(name), "%s.arguments", prefix);
        text_of(name, f->argbuf);
        snprintf(name, sizeof(name), "%s.code", prefix);
        text_of(name, f->code);
    }
}

static void variables(Variable *v)
{
    for (; v; v = v->next) {
        text_of("define.name", v->name);
        if (v->type == 0)
            number_of("define.number", v->Value());
        else if (v->type == 1)
            text_of("define.text", v->CValue());
        else
            number_of("define.of_type", v->type);
    }
}

/* ---- What the server holds ---- */

static void print_index(const char *what, struct index_data *index, int top)
{
    int i;
    MPROG_DATA *old;

    for (i = 0; i <= top; i++) {
        kind = what;
        which = index[i].virt;
        number_of("place", i);
        S(&index[i], name);
        N(&index[i], limit);
        N(&index[i], number);
        N(&index[i], loaded);
        N(&index[i], progtypes);
        for (old = index[i].mobprogs; old; old = old->next) {
            number_of("old_program.type", old->type);
            text_of("old_program.arglist", old->arglist);
            text_of("old_program.comlist", old->comlist);
        }
        functions("program", index[i].mobprogs2);
        functions("program", index[i].objprogs2);
        variables(index[i].global_vars);
    }
}

static void print_room(int, struct room_data *room, void *)
{
    struct room_data rest = *room, fresh;
    int i;

    memset(&fresh, 0, sizeof(fresh));
    kind = "room";
    which = room->number;
    S(room, name);
    S(room, description);
    N(room, zone);
    N(room, room_flags);
    N(room, sector_type);
    N(room, tele_time);
    N(room, tele_targ);
    N(room, tele_mask);
    N(room, tele_cnt);
    N(room, river_speed);
    N(room, river_dir);
    N(room, moblim);
    for (i = 0; i < NUM_OF_DIRS; i++) {
        struct room_direction_data *exit = room->dir_option[i];
        if (!exit)
            continue;
        number_of("exit", i);
        text_of("exit.description", exit->general_description);
        text_of("exit.keyword", exit->keyword);
        number_of("exit.info", exit->exit_info);
        number_of("exit.key", exit->key);
        number_of("exit.to_room", exit->to_room);
        rest.dir_option[i] = 0;
    }
    extra(room->ex_description);
    functions("program", room->roomprogs2);
    variables(room->global_vars);

    rest.number = 0;
    rest.name = rest.description = 0;
    rest.ex_description = 0;
    rest.zone = 0;
    rest.room_flags = 0;
    rest.sector_type = rest.tele_time = rest.tele_mask = rest.tele_cnt = 0;
    rest.tele_targ = 0;
    rest.river_speed = rest.river_dir = 0;
    rest.moblim = 0;
    rest.roomprogs2 = 0;
    rest.global_vars = 0;
    nothing_else(&rest, &fresh, sizeof(rest));
}

/* Before renum_zone_table: the numbers of the file. */
static void print_zones(void)
{
    struct reset_com *c;
    int i;

    kind = "zone";
    for (i = 0; i <= top_of_zone_table; i++) {
        struct zone_data *zone = &zone_table[i];
        which = i;
        S(zone, name);
        N(zone, top);
        N(zone, lifespan);
        N(zone, reset_mode);
        N(zone, can_swap);
        N(zone, swapped);
        N(zone, age);
        N(zone, reset_cycle);
        functions("program", zone->zoneprogs2);
        variables(zone->global_vars);
        for (c = zone->cmd; c->command != 'S'; c++) {
            start("command");
            letter(c->command);
            printf(" %d %d", c->if_flag, c->arg1);
            if (c->command != 'R')
                printf(" %d", c->arg2);
            if (c->command && strchr("MOCEPD", c->command))
                printf(" %d", c->arg3);
            putchar('\n');
        }
    }
}

static void print_place(const struct index_data *index, int place)
{
    if (place < 0)
        printf(" -");
    else
        printf(" %d", index[place].virt);
}

/* After it: whom and what a command found. */
static void print_found(void)
{
    struct reset_com *c;
    int i;

    kind = "zone";
    for (i = 0; i <= top_of_zone_table; i++) {
        which = i;
        for (c = zone_table[i].cmd; c->command != 'S'; c++) {
            start("found");
            letter(c->command);
            if (c->command && strchr("MC", c->command))
                print_place(mob_index, c->arg1);
            if (c->command && strchr("LOGEPX", c->command))
                print_place(obj_index, c->arg1);
            /* If the first is not found, arg3 is left over from another command. */
            if (c->command == 'P' && c->arg1 >= 0)
                print_place(obj_index, c->arg3);
            putchar('\n');
        }
    }
}

static void print_monster(const char *what, struct char_data *mob)
{
    struct char_data *rest, *fresh;
    int i;

    kind = what;
    if (!mob) {
        number_of("unreadable", 1);
        return;
    }
    SS(mob, player.name);
    SS(mob, player.short_descr);
    SS(mob, player.long_descr);
    SS(mob, player.description);
    SS(mob, player.sounds);
    SS(mob, player.distant_snds);
    N(mob, nr);
    N(mob, specials.mob_act);
    N(mob, specials.flags);
    N(mob, specials.affected_by[0]);
    N(mob, specials.affected_by[1]);
    N(mob, specials.alignment);
    N(mob, mult_att);
    N(mob, player.level[WARRIOR_LEVEL_IND]);
    N(mob, player.maxlevel);
    N(mob, player.minlevel);
    N(mob, player.sex);
    N(mob, player.clss);
    N(mob, player.weight);
    N(mob, player.height);
    N(mob, race);
    N(mob, points.hitroll);
    N(mob, points.armor);
    N(mob, points.hit);
    N(mob, points.max_hit);
    N(mob, points.mana);
    N(mob, points.max_mana);
    N(mob, points.move);
    N(mob, points.max_move);
    N(mob, points.gold);
    N(mob, points.exp);
    N(mob, points.damroll);
    N(mob, specials.damnodice);
    N(mob, specials.damsizedice);
    N(mob, specials.position);
    N(mob, specials.default_pos);
    N(mob, immune);
    N(mob, M_immune);
    N(mob, susc);
    for (i = 0; i < 3; i++)
        N(mob, specials.conditions[i]);
    for (i = 0; i < 5; i++)
        N(mob, specials.apply_saving_throw[i]);
    N(mob, abilities.str);
    N(mob, abilities.intel);
    N(mob, abilities.wis);
    N(mob, abilities.dex);
    N(mob, abilities.con);
    N(mob, abilities.cha);
    N(mob, specials.tick);
    number_of("sound_timer", mob->sound_timer != 0);

    CREATE(fresh, struct char_data, 1);
    clear_char(fresh);
    CREATE(rest, struct char_data, 1);
    memcpy(rest, mob, sizeof(*rest));
    rest->player.name = rest->player.short_descr = rest->player.long_descr = 0;
    rest->player.description = rest->player.sounds = rest->player.distant_snds = 0;
    rest->player.level[WARRIOR_LEVEL_IND] = 0;
    rest->player.maxlevel = rest->player.minlevel = 0;
    rest->player.sex = 0;
    rest->player.clss = 0;
    rest->player.weight = rest->player.height = 0;
    rest->player.time = fresh->player.time; /* born and here since this moment */
    rest->nr = 0;
    rest->specials.mob_act = rest->specials.flags = 0;
    rest->specials.affected_by[0] = rest->specials.affected_by[1] = 0;
    rest->specials.alignment = 0;
    rest->mult_att = 0;
    rest->race = 0;
    rest->points.hitroll = rest->points.damroll = 0;
    rest->points.armor = fresh->points.armor;
    rest->points.hit = rest->points.max_hit = 0;
    rest->points.mana = rest->points.max_mana = 0;
    rest->points.move = rest->points.max_move = 0;
    rest->points.gold = 0;
    rest->points.exp = 0;
    rest->specials.damnodice = rest->specials.damsizedice = 0;
    rest->specials.position = fresh->specials.position;
    rest->specials.default_pos = fresh->specials.default_pos;
    rest->immune = rest->M_immune = rest->susc = 0;
    memset(rest->specials.conditions, 0, sizeof(rest->specials.conditions));
    memset(rest->specials.apply_saving_throw, 0, sizeof(rest->specials.apply_saving_throw));
    rest->abilities = fresh->abilities;
    rest->specials.tick = 0;
    rest->sound_timer = 0;
    nothing_else(rest, fresh, sizeof(*rest));
    FREE(rest);
    FREE(fresh);
}

static void print_item(const char *what, struct obj_data *obj)
{
    struct obj_data rest, fresh;
    int i;

    kind = what;
    if (!obj) {
        number_of("unreadable", 1);
        return;
    }
    SS(obj, name);
    SS(obj, short_description);
    SS(obj, description);
    SS(obj, action_description);
    N(obj, item_number);
    N(obj, obj_flags.type_flag);
    N(obj, obj_flags.extra_flags);
    N(obj, obj_flags.wear_flags);
    for (i = 0; i < 4; i++)
        N(obj, obj_flags.value[i]);
    N(obj, obj_flags.weight);
    N(obj, obj_flags.cost);
    N(obj, obj_flags.cost_per_day);
    N(obj, obj_flags.level);
    N(obj, obj_flags.durability);
    N(obj, obj_flags.encumbrance);
    N(obj, obj_flags.tick);
    for (i = 0; i < MAX_OBJ_AFFECT; i++) {
        start("affected");
        printf("%d %ld\n", obj->affected[i].location, obj->affected[i].modifier);
    }
    extra(obj->ex_description);
    number_of("sound_timer", obj->sound_timer != 0);

    memset(&fresh, 0, sizeof(fresh));
    clear_object(&fresh);
    memset(&rest, 0, sizeof(rest));
    memcpy(&rest, obj, sizeof(rest));
    rest.name = rest.short_description = rest.description = rest.action_description = 0;
    rest.item_number = -1;
    memcpy(&rest.obj_flags, &fresh.obj_flags, sizeof(rest.obj_flags));
    memcpy(rest.affected, fresh.affected, sizeof(rest.affected));
    rest.ex_description = 0;
    rest.sound_timer = 0;
    nothing_else(&rest, &fresh, sizeof(rest));
    /* of obj_flags, what is not printed */
    number_of("other_flags", obj->obj_flags.cont_weight || obj->obj_flags.timer ||
              obj->obj_flags.no_loot || obj->obj_flags.sample_level);
}

/* shop.c keeps this to itself: the same declaration, and where the shops are. */
struct shop_data
{
	int producing[5];
	double profit_buy;
	double profit_sell;
	byte type[5];
	char *no_such_item1;
	char *no_such_item2;
	char *missing_cash1;
	char *missing_cash2;
	char *do_not_buy;
	char *message_buy;
	char *message_sell;
	int temper1;
	int temper2;
	int keeper;
	int with_who;
	room_num in_room;
	int open1,open2;
	int close1,close2;
	int gold;
	int deficit_gold;
};
extern struct shop_data *shop_index;
extern int number_of_shops;
void boot_the_shops(void);

static void print_shops(void)
{
    int i, j;

    kind = "shop";
    for (i = 0; i < number_of_shops; i++) {
        struct shop_data *shop = &shop_index[i];
        which = i;
        for (j = 0; j < 5; j++) {
            start("producing");
            print_place(obj_index, shop->producing[j]);
            putchar('\n');
        }
        start("profit_buy");
        printf("%.17g\n", shop->profit_buy);
        start("profit_sell");
        printf("%.17g\n", shop->profit_sell);
        for (j = 0; j < 5; j++)
            number_of("type", shop->type[j]);
        S(shop, no_such_item1);
        S(shop, no_such_item2);
        S(shop, do_not_buy);
        S(shop, missing_cash1);
        S(shop, missing_cash2);
        S(shop, message_buy);
        S(shop, message_sell);
        N(shop, temper1);
        N(shop, temper2);
        /* 0 stands for nobody, and also for the first monster of the file. */
        start("keeper");
        print_place(mob_index, shop->keeper ? shop->keeper : -1);
        putchar('\n');
        N(shop, with_who);
        N(shop, in_room);
        N(shop, open1);
        N(shop, close1);
        N(shop, open2);
        N(shop, close2);
        N(shop, gold);
        N(shop, deficit_gold);
    }
}

/* ---- What the server makes ---- */

static void with_seed(uint64_t s)
{
    seed = s;
    init_mm();
    drawn = 0;
}

/* The record of a monster, which draws some of its numbers when it is read, and two copies.
 * Then an item as the file has it, and a copy. */
static void print_copies(uint64_t s)
{
    int i, j, before;

    for (i = 0; i <= top_of_mobt; i++) {
        which = mob_index[i].virt;
        before = mob_index[i].number;
        with_seed(s + which);
        mob_index[i].proto = 0;
        for (j = 0; j < 2; j++) {
            struct char_data *mob = make_mobile(i, REAL);
            print_monster(j ? "second_mob" : "first_mob", mob);
            if (!mob)
                break;
        }
        number_of("drawn", drawn);
        number_of("more", mob_index[i].number - before);
    }
    for (i = 0; i <= top_of_objt; i++) {
        which = obj_index[i].virt;
        before = obj_index[i].number;
        with_seed(s + which);
        print_item("exact_obj", make_object(i, REAL | NORAND));
        print_item("varied_obj", make_object(i, REAL));
        number_of("drawn", drawn);
        number_of("more", obj_index[i].number - before);
    }
}

int main(int argc, char **argv)
{
    int i;

    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    event_init();
    pulse = 1; /* a server that runs draws no time for the first sound */

    boot_mobiles(MOB_FILE);
    boot_mprog();
    boot_mprog2(0);
    setup_random_tree();
    boot_objects(OBJ_FILE);
    boot_oprog2(0);
    init_world();
    boot_zones(ZONE_FILE);
    boot_zprog2(0);
    boot_world(WORLD_FILE);
    boot_rprog2(0);
    print_zones();
    renum_zone_table();
    boot_the_shops();

    print_found();
    room_iterate((room_iterate_func)print_room, 0);
    print_index("mob_index", mob_index, top_of_mobt);
    print_index("obj_index", obj_index, top_of_objt);
    print_shops();
    kind = "total";
    which = 0;
    number_of("top_of_world", top_of_world);

    for (i = 1; i < argc; i++)
        print_copies(strtoull(argv[i], 0, 10));
    fflush(stdout);
    return 0;
}
