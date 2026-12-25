/* What monsters can do besides walking and blows, by the engine that 37 of the server's procedures share
 * (engine.c): for a driver that has land.h and did(), which notes who did what to whom, and that includes
 * engine.c with its do_abilities called uses_engine. Its requests:
 *
 *   weather SKY SUN           SKY_* and SUN_*
 *   begins C NAME             the procedure of this name makes C able: SPEC_INIT
 *   left C LOST MANA MOVE     C has lost so many hit points, and has so much mana and movement left
 *   learns C SKILL PERCENT    C knows this so well
 *   acts C NAME idle|fight    the procedure has its turn. What it does is not done but noted, as
 *                             "sets-off-N", with the number of the spell or skill
 *
 * and these have an answer of their own:
 *
 *   able C                    its classes and levels, what it has of mana and movement and can have, and
 *                             all that it knows
 *   worth C                   for each ability that anything in the engine judges its number, and how
 *                             much it is worth to C now
 *   lists NAME                what the procedure can do in a fight and in peace: a set in each [] */

#include "limits.h"
#include "multiclass.h"
#include "spell_util.h"

#define PROCEDURES(X) \
    X(generic_mage) X(old_generic_cleric) X(generic_warrior) X(generic_thief) X(generic_paladin) \
    X(generic_druid) X(generic_psi) X(generic_ranger) X(rivendell_gandalf) X(nightmare) \
    X(mage_guildmasters) X(cleric_guildmasters) X(thief_guildmasters) X(bard_guildmasters) \
    X(warrior_guildmasters) X(paladin_guildmasters) X(druid_guildmasters) X(psi_guildmasters) \
    X(ranger_guildmasters) X(githyanki_knight) X(githyanki_mage) X(astral_beholder) \
    X(astral_spy) X(astral_ranger) X(alkian_warrior) X(alkian_fetch) X(alkian_holly) \
    X(alkian_demonspawn) X(alkian_undertaker) X(generic_alkian) X(alkian_master) X(deep_warrior)

#define DECLARED(name) SPECIAL(name);
PROCEDURES(DECLARED)
#undef DECLARED

static spec_proc_func procedure_of(const char *name)
{
#define NAMED(one) if (!strcmp(name, #one)) return one;
    PROCEDURES(NAMED)
#undef NAMED
    fprintf(stderr, "there is no procedure %s\n", name);
    exit(2);
}

/* ---- The engine, with what it does noted ---- */

static void sets_off(struct char_data *ch, struct char_data *victim)
{
    static const char *words[MAX_SKILLS];
    int which = about_to->number;

    if (!words[which]) {
        char text[32];
        sprintf(text, "sets-off-%d", which);
        words[which] = strdup(text);
    }
    did(words[which], ch, victim);
}

static bool is_listing;

static void print_sets(int sets[][MAX_SET_SIZE])
{
    for (int s = 0; sets[s][0]; s++) {
        printf(" [");
        for (int a = 0; sets[s][a]; a++)
            if (spell_by_number(abs(sets[s][a]))->logic_pointer) printf(" %d", sets[s][a]);
        printf(" ]");
    }
}

/* This has the place of the server's, for all procedures. */
int do_abilities(struct char_data *ch, int fight[][MAX_SET_SIZE], int peace[][MAX_SET_SIZE], int cmd)
{
    if (!is_listing) return uses_engine(ch, fight, peace, cmd);
    printf("fight");
    print_sets(fight);
    printf(" peace");
    print_sets(peace);
    putchar('\n');
    return TRUE;
}

/* ---- The requests ---- */

static void abilities_weather(void)
{
    weather_info.sky = number();
    weather_info.sunlight = number();
}

static void abilities_begin(void)
{
    struct char_data *ch = who[number()];

    procedure_of(word())(ch, 0, 0, 0, SPEC_INIT);
}

static void abilities_left(void)
{
    struct char_data *ch = who[number()];

    GET_HIT(ch) -= number();
    update_pos(ch);
    GET_MANA(ch) = number();
    GET_MOVE(ch) = number();
}

static void abilities_learn(void)
{
    struct char_data *ch = who[number()];
    int which = number();

    if (!ch->skills) SpaceForSkills(ch);
    learns(ch, which, number());
}

static void abilities_act(void)
{
    struct char_data *ch = who[number()];
    spec_proc_func acts = procedure_of(word());
    int type = strcmp(word(), "idle") ? SPEC_FIGHT : SPEC_IDLE;

    if (acts(ch, 0, 0, 0, type)) did("acted", ch);
}

static void abilities_able(void)
{
    struct char_data *ch = who[number()];

    printf("%d of", ch->player.clss);
    for (int i = 0; i <= MAX_LEVEL_IND; i++) printf(" %d", GET_LEVEL(ch, i));
    printf(" mana %d %d movement %d %d", GET_MANA(ch), GET_MAX_MANA(ch), GET_MOVE(ch), GET_MAX_MOVE(ch));
    for (int i = 0; ch->skills && i < MAX_SKILLS; i++)
        if (ch->skills[i].learned) printf(" %d:%d", i, (int)ch->skills[i].learned);
    putchar('\n');
}

static void abilities_worth(void)
{
    struct char_data *ch = who[number()];
    int disarms = has_learned(ch, SKILL_DISARM);

    for (int i = 0; i <= spell_count; i++) {
        struct spell_info *ability = &spell_list[i];
        struct char_data *victim;

        if (!ability->name || !ability->logic_pointer) continue;
        victim = get_a_victim(ch, ability);
        printf(" %d:%d", ability->number, victim ? ability->logic_pointer(ch, victim) : 0);
    }
    /* logic_disarm() has taught it. That is for its turn to do. */
    if (ch->skills) learns(ch, SKILL_DISARM, disarms);
    putchar('\n');
}

static void abilities_list(void)
{
    static struct char_data nobody;

    is_listing = true;
    procedure_of(word())(&nobody, 0, 0, 0, SPEC_IDLE);
    is_listing = false;
}

/* Those that answer "done". */
static bool abilities_happen(const char *kind)
{
    if (!strcmp(kind, "weather")) abilities_weather();
    else if (!strcmp(kind, "begins")) abilities_begin();
    else if (!strcmp(kind, "left")) abilities_left();
    else if (!strcmp(kind, "learns")) abilities_learn();
    else if (!strcmp(kind, "acts")) abilities_act();
    else return false;
    return true;
}

static bool abilities_answer(const char *kind)
{
    if (!strcmp(kind, "able")) abilities_able();
    else if (!strcmp(kind, "worth")) abilities_worth();
    else if (!strcmp(kind, "lists")) abilities_list();
    else return false;
    return true;
}
