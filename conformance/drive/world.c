/* The world as the C++ server has it: this program is linked with the server's own objects
 * (compile::driver) and has nothing in it that reads a file of the world or draws a copy.
 *
 *   world [SEED...]
 *   world history FILE
 *   world heal TIMES LEVEL...
 *   world begins SEED
 *   world plain SEED    as begins, without special assignments
 *
 * In the folder that the server would run in, it calls what boot_db (db.c) calls for the world,
 * in the same order, and prints all that the server then holds. Players, saved corpses, resets,
 * help and messages are left out. Then, for each SEED, it has the server make copies of every
 * monster and item, with random numbers that follow from the seed. With a history it prints none of
 * this, but has monsters and items come and go: see "Who comes and goes". With `heal`, a cleric of
 * each level casts each healing spell so many times, and it prints the least that one gave. With
 * `begins`, a line for each kind of monster says what the first one has as it is made, with all that
 * its procedure or its shop gives it (SPEC_INIT).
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
#include "multiclass.h"
#include "db.random.h"
#include "varfunc.h"
#include "proto.h"
#include "spells.h"
#include "spelltab.h"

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

/* Monsters are born then. NOW in conformance/src/world.rs. */
time_t time(time_t *out) __THROW
{
    if (out)
        *out = 1749999990;
    return 1749999990;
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

/* The entry in front of a table, for what is of no kind, and what came of making one. */
static void print_none(const char *what, struct index_data *index, void *made)
{
    print_index(what, index - 1, 0);
    number_of("func", index[-1].func != 0);
    number_of("proto", index[-1].proto != 0);
    number_of("made", made != 0);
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

/* Those that HasClass says yes to, as bits. */
static long classes(struct char_data *ch)
{
    long bits = 0;

    for (int i = 0; i <= MAX_LEVEL_IND; i++)
        if (HasClass(ch, 1 << i)) bits |= 1 << i;
    return bits;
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
    N(mob, player.time.birth);
    N(mob, player.sex);
    N(mob, player.clss);
    number_of("HasClass", classes(mob));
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
    rest->player.time = fresh->player.time; /* here since this moment */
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
    /* It counts as what it is. */
    if (rest.counted == rest.item_number) rest.counted = -1;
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
        start("keeper");
        print_place(mob_index, shop->keeper);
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

/* PILES in conformance/src/world.rs. */
static const int piles[] = {
    1, 2, 9, 10, 11, 99, 100, 101, 999, 1000, 1001, 1999, 2000, 54321, 99999, 100000, 123456,
    2147483647
};

int generate_mob_by_level(struct char_data *target, int level);

/* What questup makes of a monster that lies there wounded, while something changes each number that it
 * writes. That ends afterwards, so what is left is the monster's own. ON_IT in conformance/src/world.rs. */
static void raise_to(struct char_data *mob, int level)
{
    static const byte on_it[] = {
        APPLY_MANA, APPLY_HIT, APPLY_MOVE, APPLY_ARMOR, APPLY_HITROLL, APPLY_DAMROLL, APPLY_NUM_DICE,
        APPLY_SIZE_DICE
    };
    size_t i;

    for (i = 0; i < sizeof(on_it); i++)
        affect_modify(mob, on_it[i], 7, 0, TRUE);
    GET_HIT(mob) = -8;
    update_pos(mob);
    generate_mob_by_level(mob, level);
    for (i = 0; i < sizeof(on_it); i++)
        affect_modify(mob, on_it[i], 7, 0, FALSE);
}

/* The record of a monster, which draws some of its numbers when it is read, and two copies. The second
 * one gets a level then: from -1 to 254, each of them for some kind (LEVELS in conformance/src/world.rs).
 * Then an item as the file has it, and a copy. Then piles of so many coins. */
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
            if (j && real_mobile(which) == i) {
                raise_to(mob, i % 256 - 1);
                print_monster("raised_mob", mob);
            }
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
    for (i = 0; i < (int)(sizeof(piles) / sizeof(*piles)); i++) {
        which = piles[i];
        with_seed(s + which);
        print_item("pile", create_money(piles[i]));
        number_of("drawn", drawn);
    }
}

/* ---- Healing ---- */

/* In magic.c. */
#define SPELL(name) \
    void name(ubyte level, struct char_data *ch, int type, struct char_data *victim, \
              struct obj_data *obj)
SPELL(spell_cure_serious);
SPELL(spell_cure_critic);
SPELL(spell_heal);

static void print_least(const char *name, SPELL((*spell)), int level, int times)
{
    struct char_data *cleric = make_mobile(0, REAL);
    int least = 0, i;

    cleric->player.clss = CLASS_CLERIC;
    GET_LEVEL(cleric, CLERIC_LEVEL_IND) = level;
    cleric->points.max_hit = 30000;
    for (i = 0; i < times; i++) {
        GET_HIT(cleric) = 1;
        spell(level, cleric, SPELL_TYPE_SPELL, cleric, 0);
        if (!i || GET_HIT(cleric) - 1 < least)
            least = GET_HIT(cleric) - 1;
    }
    printf("%s %d %d\n", name, level, least);
}

/* ---- What a monster begins with ---- */

void assign_mobiles(void);

static void print_beginner(int kind)
{
    struct char_data *mob;
    int i;

    printf("%d", mob_index[kind].virt);
    /* One stands in the wrong place of the file, and the server does not find it by its number. */
    if (real_mobile(mob_index[kind].virt) != kind) {
        printf(" is not found\n");
        return;
    }
    mob = make_mobile(kind, REAL);
    printf(" is %d of", mob->player.clss);
    for (i = 0; i <= MAX_LEVEL_IND; i++)
        printf(" %d", GET_LEVEL(mob, i));
    printf(" mana %d more %d movement %d more %d", mob->points.mana, mob->points.max_mana,
           mob->points.move, mob->points.max_move);
    printf(" gold %d has", (int)mob->points.gold);
    for (struct obj_data *item = mob->carrying; item; item = item->next_content)
        printf(" %d", obj_index[item->item_number].virt);
    printf(" space%d knows", mob->skills != 0);
    for (i = 0; mob->skills && i < MAX_SKILLS; i++)
        if (mob->skills[i].learned) printf(" %d:%d", i, (int)mob->skills[i].learned);
    printf(" drawn %ld\n", drawn);
}

/* ---- Who comes and goes ---- */

/* In find.c. No header has these. */
struct char_data *get_char_num(int nr);
struct obj_data *get_obj(char *name);

/* A history has a step on each line:
 *
 *   monster N            make_mobile
 *   item N               make_object
 *   coins                create_money, an item that no file describes
 *   player               somebody without a line, as the server has them who lost it
 *   gone N, used N       extract_char, extract_obj: of those who are there, the oldest is 0
 *   into N M             obj_to_obj: item N into item M, if M is not in N
 *   look                 who is found, the counts, and how many walks are under way
 *   seek                 get_obj, which finds an item by its name
 *   program              the program of the first kind of monster, for the oldest of them
 *   walk characters, walk items      EACH_CHARACTER, EACH_OBJECT
 *
 * Behind a walk are the steps that are done at the first of those whom it comes to, up to `turn`,
 * then those at the second, and so on up to `end`, from where on it goes on alone, or `leave`,
 * where it breaks off. All who come are counted from 0, and are called by that number. */

static char **script;
static int step_at, steps;

static struct {
    void *what;
    int is_character, is_here;
} *came;
static int all_who_came;

static void arrives(void *what, int is_character)
{
    came = (typeof(came))realloc(came, (all_who_came + 1) * sizeof(*came));
    came[all_who_came].what = what;
    came[all_who_came].is_character = is_character;
    came[all_who_came].is_here = 1;
    printf("comes %d\n", all_who_came++);
}

/* Looks at the address only: what is there may be gone. */
static void print_who(const char *what, const void *there)
{
    int i;

    printf("%s ", what);
    for (i = 0; i < all_who_came; i++)
        if (came[i].is_here && came[i].what == there)
            break;
    if (!there)
        printf("nobody\n");
    else if (i == all_who_came)
        printf("one who is gone\n");
    else
        printf("%d\n", i);
}

/* The number that somebody came with, or -1 if nobody is there. */
static int pick(int which, int is_character)
{
    int i, there = 0;

    for (i = 0; i < all_who_came; i++)
        there += came[i].is_here && came[i].is_character == is_character;
    if (!there)
        return -1;
    which %= there;
    for (i = 0; !came[i].is_here || came[i].is_character != is_character || which--; i++)
        ;
    return i;
}

static int holds(struct obj_data *outer, struct obj_data *obj)
{
    for (; obj; obj = obj->in_obj)
        if (obj == outer) return 1;
    return 0;
}

static void into(int which, int other)
{
    int i = pick(which, 0), j = pick(other, 0);
    struct obj_data *obj, *bag;

    if (i < 0 || j < 0) return;
    obj = (struct obj_data *)came[i].what;
    bag = (struct obj_data *)came[j].what;
    if (holds(obj, bag)) return;
    if (obj->in_obj) obj_from_obj(obj);
    obj_to_obj(obj, bag);
    printf("%d is in %d\n", i, j);
}

static void goes(int which, int is_character)
{
    int i = pick(which, is_character), j;

    if (i < 0)
        return;
    printf("goes %d\n", i);
    for (j = 0; !is_character && j < all_who_came; j++)
        if (came[j].is_here && !came[j].is_character &&
            holds((struct obj_data *)came[i].what, (struct obj_data *)came[j].what))
            came[j].is_here = 0;
    came[i].is_here = 0;
    if (is_character)
        extract_char((struct char_data *)came[i].what);
    else
        extract_obj((struct obj_data *)came[i].what);
}

/* All are in this room, for as long as it takes. */
static void all_in_room(long room)
{
    int i;

    for (i = 0; i < all_who_came; i++)
        if (came[i].is_here && came[i].is_character)
            ((struct char_data *)came[i].what)->in_room = room;
}

static void run_program(void)
{
    struct char_data *ch;
    int i;

    all_in_room(1);
    for (i = 0; i < all_who_came; i++) {
        ch = (struct char_data *)came[i].what;
        if (came[i].is_here && came[i].is_character && IS_NPC(ch) && !ch->nr) {
            mprog_random_trigger2(ch);
            break;
        }
    }
    all_in_room(NOWHERE);
}

static void look(void)
{
    int i;

    for (i = 0; i <= top_of_mobt; i++) {
        struct char_data *found = get_char_num(i);

        printf("monster %d: %d, ", mob_index[i].virt, mob_index[i].number);
        print_who(found && !IS_NPC(found) ? "found a player," : "found", found);
    }
    for (i = 0; i <= top_of_objt; i++) {
        printf("item %d: %d, ", obj_index[i].virt, obj_index[i].number);
        print_who("found", get_obj_num(i));
    }
    printf("walks: %d, %d\n", character_list.iters, object_list.iters);
}

enum so { TURN, END, LEAVE };

static enum so do_steps(void);

/* The steps of the next one, if there are any left. */
static int take_turn(enum so *more, const void *there)
{
    print_who("comes to", there);
    if (*more == TURN)
        *more = do_steps();
    return *more != LEAVE;
}

static void walk(int characters)
{
    enum so more = TURN;
    struct char_data *ch;
    struct obj_data *obj;
    int depth;

    if (characters) {
        EACH_CHARACTER(iter, ch)
        {
            if (!take_turn(&more, ch))
                break;
        }
        END_AITER(iter);
    } else {
        EACH_OBJECT(iter, obj)
        {
            if (!take_turn(&more, obj))
                break;
        }
        END_AITER(iter);
    }
    printf("walked\n");
    /* Steps for more than there are. */
    for (depth = 1; more == TURN && depth; step_at++) {
        depth += !strncmp(script[step_at], "walk", 4);
        depth -= !strcmp(script[step_at], "end") || !strcmp(script[step_at], "leave");
    }
}

static enum so do_steps(void)
{
    while (step_at < steps) {
        const char *step = script[step_at++];
        const char *rest = strchr(step, ' ');
        int number = rest ? atoi(rest) : 0;

        fflush(stdout); /* for when it crashes */
        if (!strcmp(step, "turn"))
            return TURN;
        if (!strcmp(step, "end"))
            return END;
        if (!strcmp(step, "leave"))
            return LEAVE;
        if (!strncmp(step, "monster", 7))
            arrives(make_mobile(number, VIRTUAL), 1);
        else if (!strncmp(step, "item", 4))
            arrives(make_object(number, VIRTUAL), 0);
        else if (!strcmp(step, "coins"))
            arrives(create_money(7), 0);
        else if (!strcmp(step, "player")) {
            struct char_data *ch;

            CREATE(ch, struct char_data, 1);
            clear_char(ch);
            array_insert(&character_list, ch);
            arrives(ch, 1);
        } else if (!strncmp(step, "gone", 4))
            goes(number, 1);
        else if (!strncmp(step, "into", 4)) {
            int which = 0, other = 0;
            sscanf(step, "into %d %d", &which, &other);
            into(which, other);
        } else if (!strncmp(step, "used", 4))
            goes(number, 0);
        else if (!strcmp(step, "look"))
            look();
        else if (!strcmp(step, "seek")) {
            char name[] = "sword";

            print_who("sword", get_obj(name));
        } else if (!strcmp(step, "program"))
            run_program();
        else if (!strncmp(step, "walk", 4))
            walk(!strcmp(step, "walk characters"));
        else {
            fprintf(stderr, "no such step: %s\n", step);
            exit(1);
        }
    }
    return END;
}

/* Does what is in the file. */
static void do_history(const char *file)
{
    char line[80];
    FILE *f = fopen(file, "r");

    while (f && fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = 0;
        script = (char **)realloc(script, (steps + 1) * sizeof(*script));
        script[steps++] = strdup(line);
    }
    with_seed(1);
    do_steps();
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
    /* db.c leaves all the procedures unassigned with -s. */
    no_specials = argc == 3 && !strcmp(argv[1], "plain");
    if (!no_specials) boot_the_shops();

    if (argc > 2 && !strcmp(argv[1], "heal")) {
        printf("heal\n");
        with_seed(1);
        for (i = 3; i < argc; i++) {
            print_least("serious", spell_cure_serious, atoi(argv[i]), atoi(argv[2]));
            print_least("critic", spell_cure_critic, atoi(argv[i]), atoi(argv[2]));
            print_least("heal", spell_heal, atoi(argv[i]), atoi(argv[2]));
        }
        fflush(stdout);
        return 0;
    }
    if (argc == 3 && (no_specials || !strcmp(argv[1], "begins"))) {
        assign_spell_pointers();
        if (!no_specials) assign_mobiles();
        pulse = 0; /* as the server starts, a first sound comes at any time */
        printf("begins\n");
        for (i = 0; i <= top_of_mobt; i++) {
            with_seed(strtoull(argv[2], 0, 10) + mob_index[i].virt);
            print_beginner(i);
        }
        printf("done\n");
        fflush(stdout);
        return 0;
    }
    if (argc == 3 && !strcmp(argv[1], "history")) {
        printf("history\n");
        do_history(argv[2]);
        printf("done\n");
        fflush(stdout);
        return 0;
    }
    if (argc == 2 && !strcmp(argv[1], "none")) {
        printf("none\n");
        print_none("mob_index", mob_index, make_mobile(-1, REAL));
        print_none("obj_index", obj_index, make_object(-1, REAL));
        fflush(stdout);
        return 0;
    }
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
