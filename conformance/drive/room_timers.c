/* The room timers in db.relate.c. Only the look is supplied here. */
#define main server_main
#include "main.c"
#undef main
#include "act.h"
#include "mobprog2.h"
#include "varfunc.h"

static void watching(struct char_data *, char *, int);
#define do_look watching
#define ban_list_element ban_list_element_for_relations
#define special_affect_type special_affect_type_for_relations
#define specialaffects specialaffects_for_relations
#define attack_hit_type attack_hit_type_for_relations
#include "db.relate.c"
#undef do_look
#undef ban_list_element
#undef special_affect_type
#undef specialaffects
#undef attack_hit_type

extern list_head pulse_events[PULSE_PER_MUD_HOUR];

static struct char_data walker, animal;
static bool river, fresh, quiet;
static int looks;
static const char *action;

static struct room_data *blank_room(int number)
{
    struct room_data *room;
    CREATE(room, struct room_data, 1);
    room->number = number;
    room->name = strdup("Bank");
    room->description = strdup("Reeds.");
    if (!room_enter(number, room))
        abort();
    return room;
}

static void rebuild()
{
    if (real_roomp(1)) {
        if (real_roomp(1)->people) abort();
        room_remove(1);
    }
    struct room_data *room = blank_room(1);
    if (river) {
        room->sector_type = SECT_WATER_NOSWIM;
        room->river_speed = 1;
        room->river_dir = 0;
        CREATE(room->dir_option[0], struct room_direction_data, 1);
        room->dir_option[0]->exit_info = EX_ISDOOR | EX_CLOSED;
        room->dir_option[0]->to_room = 2;
    } else {
        room->tele_time = 1;
        room->tele_mask = TELE_LOOK;
        room->tele_targ = 2;
    }
    fresh = true;
}

static void place_at(struct char_data *who, int room)
{
    if (who->in_room != NOWHERE) char_from_room(who);
    char_to_room(who, room);
}

static bool doing(const char *what)
{
    return !strcmp(action, what);
}

static void watching(struct char_data *, char *, int)
{
    looks++;
}

static event_t *armed()
{
    struct room_data *room = real_roomp(1);
    return river ? room->river_event : room->tele_event;
}

static void rings()
{
    struct room_data *room = real_roomp(1);
    if (quiet && doing("rides")) REMOVE_BIT(room->tele_mask, TELE_LOOK);
    if (doing("blocked")) {
        if (river) room->dir_option[0]->to_room = 1;
        else room->tele_targ = 1;
    } else if (doing("repeats")) {
        if (river) {
            SET_BIT(AFF_FLAGS(&walker), AFF_FLYING);
            SET_BIT(AFF_FLAGS(&animal), AFF_FLYING);
        } else SET_BIT(room->tele_mask, TELE_RANDOM);
    }
    pulse = armed() ? armed()->when : next_pulse(1);
    event_process(pulse);

    room = real_roomp(1);
    if (river) {
        room->dir_option[0]->to_room = 2;
        REMOVE_BIT(AFF_FLAGS(&walker), AFF_FLYING);
        REMOVE_BIT(AFF_FLAGS(&animal), AFF_FLYING);
    } else {
        room->tele_targ = 2;
        room->tele_mask = TELE_LOOK;
    }
}

static void occupied_by(struct char_data *next)
{
    if (walker.in_room == 1) place_at(&walker, 2);
    if (animal.in_room == 1) place_at(&animal, 2);
    if (next) place_at(next, 1);
}

static void read_bank()
{
    struct room_data *was = real_roomp(1);
    RoomLoad(&walker, 1, 1, "Bank");
    if (real_roomp(1) != was || strcmp(was->name, "Changed")) abort();
}

/* One room at its old number. Read the actual constant and the live
   variable independently, including immediately after each read. */
static long value_of(Variable *v, const char *name)
{
    if (!v) return 0;
    if (v->next || v->type != 0 || strcasecmp(v->name, name)) abort();
    return v->Value();
}

static void bell(const char *what)
{
    if (!strcmp(what, "reset") || !strcmp(what, "rebuild")) {
        river = false;
        place_at(&walker, 2);
        rebuild();
    } else if (!strcmp(what, "reads_again")) {
        read_bank();
    } else if (!strcmp(what, "knock")) {
        char word[] = "knock", empty[] = "";
        place_at(&walker, 1);
        if (!rprog_command_trigger(word, empty, &walker)) abort();
        place_at(&walker, 2);
    } else if (!strcmp(what, "read")) {
        char file[] = "file roomprog2";
        int before = walker.player.trust;
        walker.player.trust = TRUST_LORD;
        do_make(&walker, file, 0);
        walker.player.trust = before;
    } else abort();
    struct room_data *room = real_roomp(1);
    long note = value_of(room->global_vars, "NOTE");
    Function *f = room->roomprogs2;
    if ((note != 0) != (f != NULL)) abort();
    if (f && (f->next || strcasecmp(f->name, "command_prog"))) abort();
    printf("%ld %ld\n", note, value_of(room->vars, "heard"));
    fflush(stdout);
}

static void step()
{
    bool rode = false;
    looks = 0;
    fresh = false;
    if (doing("river") || doing("teleport") || doing("quiet")) {
        quiet = doing("quiet");
        river = doing("river");
        place_at(&walker, 2);
        place_at(&animal, 2);
        rebuild();
        fresh = false;
    } else if (doing("rides")) {
        place_at(&animal, 1);
        place_at(&walker, 1);
        SET_BIT(AFF_FLAGS(&walker), AFF_FLYING);
        MOUNTED(&walker) = &animal;
        RIDDEN(&animal) = &walker;
        GET_POS(&walker) = POSITION_MOUNTED;
        rings();
        rode = MOUNTED(&walker) == &animal && RIDDEN(&animal) == &walker &&
            GET_POS(&walker) == POSITION_MOUNTED;
        Dismount(&walker, &animal, POSITION_STANDING);
        REMOVE_BIT(AFF_FLAGS(&walker), AFF_FLYING);
    } else if (doing("arrives") || doing("beast") || doing("empty")) {
        occupied_by(doing("empty") ? 0 : doing("arrives") ? &walker : &animal);
    } else if (doing("rebuild")) rebuild();
    else if (doing("reads_again") || doing("rearms")) {
        read_bank();
        if (doing("rearms")) occupied_by(&walker);
    }
    else if (doing("clears")) {
        static struct descriptor_data builder;
        builder.character = &walker;
        walker.desc = &builder;
        char field[] = "tele 0 0 0";
        do_edit(&walker, field, 0);
        walker.desc = NULL;
        builder.character = NULL;
        rings();
        if (walker.in_room != 0) abort();
    }
    else if (doing("change")) {
        struct room_data *room = real_roomp(1);
        if (river) room->river_speed = !room->river_speed;
        else room->tele_time = !room->tele_time;
    } else if (doing("tick") || doing("repeats") || doing("blocked")) rings();
    else abort();

    int pending = 0;
    for (int i = 0; i < PULSE_PER_MUD_HOUR; i++)
        for (list_element *it = pulse_events[i].first; it; it = it->next) {
            if ((event_t *) it != armed()) abort();
            pending++;
        }
    if ((pending != 0) != (armed() != NULL)) abort();
    struct room_data *room = real_roomp(1);
    printf("%d %d %d %d %d %d %d %d\n",
           river ? room->river_speed : room->tele_time,
           walker.in_room == 1, animal.in_room == 1,
           pending, looks, fresh, doing("repeats"), rode);
    fflush(stdout);
}

int main()
{
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    array_init(&object_list, 1, 1);
    CREATE(zone_table, struct zone_data, 1);
    zone_table[0].top = 2;
    top_of_zone_table = 0;
    zone_table[0].name = strdup("Pools");
    event_init();
    blank_room(0);
    blank_room(2);
    clear_char(&walker);
    clear_char(&animal);
    walker.player.name = ss_make("Sedge");
    walker.player.godinfo.cmdset = GCMD_REDIT;
    animal.player.name = ss_make("Heron");
    animal.specials.mob_act = ACT_ISNPC;
    array_insert(&character_list, &walker);
    array_insert(&character_list, &animal);
    char request[64];
    while (fgets(request, sizeof request, stdin)) {
        action = strtok(request, " \n");
        if (!action) return 2;
        if (!strncmp(action, "bell-", 5)) bell(action + 5);
        else step();
    }
    return 0;
}
