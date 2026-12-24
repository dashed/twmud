/* What monsters do by themselves in the C++ server: this program is linked with the server's own
 * objects (compile::driver). It reads a request from each line: those of land.h, and
 *
 *   kinds N                   there are N kinds of monsters; their numbers follow from 1
 *   connect C                 C reads from now on
 *   feels C hate|fear D       AddHated or AddFeared
 *   forgets C hate|fear D     RemHated or RemFeared
 *   dislikes C hate|fear WHAT WHICH
 *                             AddHatred or AddFears: OP_*, and the number for it
 *   forgiven C                DeleteHatreds and DeleteFears, as after a death
 *   leaves C                  extract_char, after C has lost the link
 *   returns C ROOM NAMES SHORT
 *                             somebody else in memory, who is C from now on
 *   over                      the pulse is over: free_the_gone
 *   casts C                   magic_user, the procedure of many mages, has its turn with C; the answer
 *                             is what it returns
 *   feelings                  what everybody feels, a line for each; what was read; and an empty line
 *
 * All others answer "done". */

#define main server_main
#include "main.c"
#undef main

#include "opinion.h"
#include "spec.h"
#include "land.h"
#include "listeners.h"

/* ---- Hatred and fear ---- */

/* As boot_world has it: the first kind is entry 0. */
static void kinds(void)
{
    top_of_mobt = number() - 1;
    CREATE(mob_index, struct index_data, top_of_mobt + 1);
    for (int i = 0; i <= top_of_mobt; i++) mob_index[i].virt = i + 1;
}

/* Whether it is hatred. Else it is fear. */
static bool is_hatred(void) { return !strcmp(word(), "hate"); }

static void feels(void)
{
    struct char_data *ch = who[number()];

    (is_hatred() ? AddHated : AddFeared)(ch, who[number()]);
}

static void forgets(void)
{
    struct char_data *ch = who[number()];

    (is_hatred() ? RemHated : RemFeared)(ch, who[number()]);
}

static void dislikes(void)
{
    struct char_data *ch = who[number()];
    bool hatred = is_hatred();
    long what = number();

    (hatred ? AddHatred : AddFears)(ch, what, number());
}

static void forgiven(void)
{
    struct char_data *ch = who[number()];

    DeleteHatreds(ch);
    DeleteFears(ch);
}

static void leaves(void)
{
    long c = number();
    struct char_data *ch = who[c];

    if (ch->desc) ch->desc->character = 0;
    ch->desc = 0;
    extract_char(ch);
    who[c] = 0;
}

static void returns(void)
{
    int all = characters;

    characters = number();
    new_character();
    characters = all;
}

/* The one who came last first, and -1 for whoever is away. */
static void print_people(const struct char_list *one)
{
    for (; one; one = one->next) {
        printf(" %d:", character(one->op_ch));
        put_text(one->name);
    }
}

static void feelings(void)
{
    for (int c = 0; c < characters; c++) {
        struct char_data *ch = who[c];

        if (!ch) continue;
        printf("%d hateful %d", c, !!IS_SET(ch->specials.mob_act, ACT_HATEFUL));
        print_people(ch->hates.clist);
        printf(" afraid %d", !!IS_SET(ch->specials.mob_act, ACT_AFRAID));
        print_people(ch->fears.clist);
        for (int d = 0; d < characters; d++)
            if (who[d]) printf(" %d%d", !!Hates(ch, who[d]), !!Fears(ch, who[d]));
        putchar('\n');
    }
    listeners_print();
    putchar('\n');
}

SPECIAL(magic_user);

static bool obey(char *kind)
{
    if (!strcmp(kind, "casts")) {
        printf("%d\n", magic_user(who[number()], 0, 0, 0, SPEC_IDLE));
        return true;
    }
    if (!strcmp(kind, "feelings")) {
        feelings();
        return true;
    }
    if (!strcmp(kind, "kinds")) kinds();
    else if (!strcmp(kind, "connect")) listeners_connect();
    else if (!strcmp(kind, "feels")) feels();
    else if (!strcmp(kind, "forgets")) forgets();
    else if (!strcmp(kind, "dislikes")) dislikes();
    else if (!strcmp(kind, "forgiven")) forgiven();
    else if (!strcmp(kind, "leaves")) leaves();
    else if (!strcmp(kind, "returns")) returns();
    else if (!strcmp(kind, "over")) free_the_gone();
    else return false;
    puts("done");
    return true;
}

int main(void)
{
    setvbuf(stdout, 0, _IOFBF, 1 << 16);
    open_statlog("/dev/null");
    land_forget = listeners_forget;
    return land_serve(obey);
}
