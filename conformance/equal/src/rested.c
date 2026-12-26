// PART rested.part: interpreter.c /time_off \/= SECS_PER_MUD_HOUR;/,/^    }$/
// WRONG an_hour_that_counts_once_there_is_noticed: s/time_off \*= ?2/time_off *= 1/
// WRONG more_than_they_can_have_there_is_noticed: s/after < most \? after : most/after/
/* How much an hour gives back, and how much somebody can have, is proved with recovery.c. Here each is
 * any number. */
#define hit_limit hit_limit_by_the_rules
#define mana_limit mana_limit_by_the_rules
#define move_limit move_limit_by_the_rules
#include "limits.c"
#undef hit_limit
#undef mana_limit
#undef move_limit
#include "db.h"
#include "periodic.h"

struct rest {
    int away, room;
    int hit, most_hit, hit_an_hour, mana_an_hour, movement_an_hour;
    sh_int mana, most_mana, movement, most_movement;
    ubyte room_exists;
    /* How often they have read something, and how often an hour was asked for while they did not sleep. */
    ubyte told, awake, home;
};

struct rest *asked;

static int an_hour(struct char_data *ch, int gives)
{
    if (GET_POS(ch) != POSITION_SLEEPING) asked->awake++;
    return gives;
}

/* recovery.c checks who gets this message. Here count the occasions for it. */
void feels_at_home(struct char_data *ch) { asked->home++; }
int hit_gain(struct char_data *ch) { return an_hour(ch, asked->hit_an_hour); }
int mana_gain(struct char_data *ch) { return an_hour(ch, asked->mana_an_hour); }
int move_gain(struct char_data *ch) { return an_hour(ch, asked->movement_an_hour); }
int hit_limit(struct char_data *ch) { return asked->most_hit; }
int mana_limit(struct char_data *ch) { return asked->most_mana; }
int move_limit(struct char_data *ch) { return asked->most_movement; }
void send_to_char(const char *messg, struct char_data *ch) { asked->told++; }

struct room_data *real_roomp(room_num virt)
{
    extern struct room_data any_room;

    return asked->room_exists ? &any_room : 0;
}

static void rests(struct char_data *ch, int time_off)
{
#include "rested.part"
}

extern "C" int cpp_come_back(int has, int gain, int hours, int most)
{
    return come_back(has, gain, hours, most);
}

extern "C" void cpp_rests(struct rest *is)
{
    ANYBODY(who);

    asked = is;
    who->in_room = is->room;
    GET_HIT(who) = is->hit;
    GET_MANA(who) = is->mana;
    GET_MOVE(who) = is->movement;
    rests(who, is->away);
    is->hit = GET_HIT(who);
    is->mana = GET_MANA(who);
    is->movement = GET_MOVE(who);
}
