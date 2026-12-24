/* The spells and skills as the server has them: this program is linked with the server's own
 * objects (compile::driver) and knows nothing of them itself.
 *
 * Its input is a request on each line. The answer to this one is some lines and an empty one:
 *
 *   table                every entry of spell_list that has a name: number, name, beats, lowest
 *                        position, mana, targets, modifiers, learn_rate, what use can teach at most,
 *                        whether there is a function that casts it, and the least level of each class
 *
 * and to the others a line:
 *
 *   find NAME            the number of the spell that locate_spell finds, 0 for none
 *   seed N               the random numbers start again from here
 *   who GOD CLASSES LEVEL*11 STR INT WIS DEX CON CHA ALIGNMENT SEX RACE
 *                        a player like this is the one that the rest is about. The answer is their
 *                        six abilities as they count: each race has its limits
 *   classes              how many classes they have, whether it is one, and the best for magic
 *   skills KNOWN         if they know this much of each skill: its number, CanLearn, skill_chance,
 *                        and of skill_learn what they know then, whether they read about it, and
 *                        how many random numbers were drawn
 */

#define main server_main
#include "main.c"
#undef main

#include <stdint.h>

#include "multiclass.h"
#include "race.h"
#include "spell_util.h"
#include "spells.h"
#include "spelltab.h"
#include "utility.h"

#ifndef __THROW
#define __THROW
#endif

int get_from_q(struct txt_q *queue, char *dest, int max);
int CanLearn(struct char_data *ch, struct spell_info *spell);

/* ---- The random numbers, as in drive/world.c ---- */

static uint64_t seed;
static long drawn; /* how often random() was asked */

long random(void) __THROW
{
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    drawn++;
    return (long)((z ^ (z >> 31)) >> 33);
}

/* ---- The tables ---- */

static void table(void)
{
    for (int i = 0; i < MAX_SPL_LIST; i++) {
        struct spell_info *spell = &spell_list[i];
        if (!spell->name) continue;
        printf("%d\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d", spell->number, spell->name, spell->beats,
               spell->minimum_position, spell->min_usesmana, spell->targets, spell->modifiers,
               spell->learn_rate, LEARNED(spell), spell->spell_pointer != 0);
        for (int c = 0; c <= MAX_LEVEL_IND; c++) printf("%c%d", c ? ' ' : '\t', spell->min_level[c]);
        putchar('\n');
    }
}

/* ---- Somebody ---- */

static struct descriptor_data connection;
static struct char_data hero;

static long word(void)
{
    char *w = strtok(0, " \n");
    if (!w) exit(3);
    return atol(w);
}

static bool was_told(void)
{
    char text[MAX_STRING_LENGTH];
    bool any = false;
    while (get_from_q(&connection.output, text, sizeof text)) any = true;
    return any;
}

static void who(void)
{
    hero.player.trust = word();
    hero.player.clss = word();
    for (int c = 0; c <= MAX_LEVEL_IND; c++) hero.player.level[c] = word();
    hero.abilities.str = word();
    hero.abilities.intel = word();
    hero.abilities.wis = word();
    hero.abilities.dex = word();
    hero.abilities.con = word();
    hero.abilities.cha = word();
    hero.specials.alignment = word();
    hero.player.sex = word();
    hero.race = word();
    printf("%d %d %d %d %d %d", GET_STR(&hero), GET_INT(&hero), GET_WIS(&hero), GET_DEX(&hero),
           GET_CON(&hero), GET_CHA(&hero));
}

/* Of every skill, when this much of it is known: whether they may learn it, how well it goes, and what
 * they learn by it. */
static void skills_at(int known)
{
    for (int skill = 1; skill < MAX_SPL_LIST; skill++) {
        struct spell_info *spell = spell_by_number(skill);
        if (!spell) continue;
        drawn = 0;
        hero.skills[skill].learned = known;
        printf("%d %d %d ", skill, CanLearn(&hero, spell), skill_chance(&hero, skill));
        skill_learn(&hero, skill);
        printf("%d %d %ld ", hero.skills[skill].learned, was_told(), drawn);
        hero.skills[skill].learned = 0;
    }
}

int main(void)
{
    char *request = 0;
    size_t size = 0;

    assign_spell_pointers();
    assign_max_race_attributes();
    clear_char(&hero);
    hero.player.name = ss_make("Hero");
    hero.desc = &connection;
    connection.character = &hero;
    CREATE(hero.skills, struct char_skill_data, MAX_SKILLS);

    while (getline(&request, &size, stdin) > 0) {
        request[strcspn(request, "\n")] = 0;
        if (!strncmp(request, "find ", 5)) {
            struct spell_info *spell = locate_spell(request + 5, 0);
            printf("%d\n", spell ? spell->number : 0);
            fflush(stdout);
            continue;
        }
        const char *what = strtok(request, " ");
        if (!strcmp(what, "table")) table();
        else if (!strcmp(what, "seed")) seed = strtoull(strtok(0, " "), 0, 10), printf("done");
        else if (!strcmp(what, "who")) who();
        else if (!strcmp(what, "classes"))
            printf("%d %d %d", HowManyClasses(&hero), IS_PURE_CLASS(&hero), BestMagicClass(&hero));
        else if (!strcmp(what, "skills")) skills_at(word());
        else exit(2);
        putchar('\n');
        fflush(stdout);
    }
    return 0;
}
