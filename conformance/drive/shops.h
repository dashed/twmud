/* Shops in a small land. telling.c, which has land.h and writes down what happens, hands what it does
 * not know to shops_obey().
 *
 *   shops DIR              what kinds of items there are, and the shops, are what the files in DIR say.
 *                          Character N, if it is a monster, is of the kind with the number N + 1
 *   chances N              both generators of random numbers begin again: srandom(N), and the other one
 *                          from the clock
 *   opens C                the keeper C has come into the world
 *   ware C KIND COST WEIGHT TYPE LEVEL FLAGS V0 V1 V2 V3
 *                          C carries another one of this kind, and this is what it is like
 *   coins C COINS          C has so many in hand
 *   trades KEEPER C COMMAND TEXT
 *                          C types the command with this number and TEXT after it where the keeper is:
 *                          what happens
 *   took                   whether the keeper took the last one: 0 or 1
 *   wares                  for each character the coins in their hand, and what they carry from the
 *                          first to the last: the kind, and all that a ware has */

#include "db.random.h"
#include "shop.h"
#include "spec.h"

void init_mm(void);
SPECIAL(shop_keeper);

static int took;
static char no_text[1];

static void shops_read(void)
{
    if (chdir(word())) {
        fprintf(stderr, "there are no files of shops\n");
        exit(2);
    }
    boot_objects(OBJ_FILE);
    /* The names that one new item in 25 gets. */
    setup_random_tree();
    /* land.rs gives the first character the third kind. */
    for (int kind = -1; kind <= top_of_mobt; kind++) mob_index[kind].virt = kind - 1;
    boot_the_shops();
}

static void shops_ware(void)
{
    struct char_data *ch = who[number()];
    struct obj_data *obj = make_object(number(), VIRTUAL | NORAND);

    obj->obj_flags.cost = number();
    obj->obj_flags.weight = number();
    obj->obj_flags.type_flag = number();
    obj->obj_flags.level = number();
    obj->obj_flags.extra_flags = number();
    for (int v = 0; v < 4; v++) obj->obj_flags.value[v] = number();
    obj_to_char(obj, ch);
}

/* A body that waits for the way back still has a number, which the way back writes over. The gold is
   in the hand of the shape. */
static int in_hand(struct char_data *ch)
{
    for (int c = 0; c < characters; c++)
        if (who[c] && who[c]->orig == ch && IS_SET(who[c]->specials.mob_act, ACT_POLYSELF)) return 0;
    return GET_GOLD(ch);
}

static void shops_wares(void)
{
    putchar('[');
    for (int c = 0; c < characters; c++) {
        printf(c ? ",[%d,[" : "[%d,[", in_hand(who[c]));
        for (struct obj_data *obj = who[c]->carrying; obj; obj = obj->next_content) {
            const struct obj_flag_data *is = &obj->obj_flags;
            printf("%s[%d,%d,%d,%d,%ld,%lu", obj == who[c]->carrying ? "" : ",",
                   obj_index[obj->item_number].virt, is->cost, is->weight, is->type_flag, is->level,
                   is->extra_flags);
            for (int v = 0; v < 4; v++) printf(",%d", is->value[v]);
            putchar(']');
        }
        printf("]]");
    }
    printf("]\n");
}

/* Whether it was one of these requests. `tell` writes what has happened. */
static bool shops_obey(char *kind, void (*tell)(void))
{
    if (!strcmp(kind, "shops")) shops_read();
    else if (!strcmp(kind, "chances")) {
        srandom(number());
        init_mm();
    }
    else if (!strcmp(kind, "opens")) shop_keeper(who[number()], 0, 0, no_text, SPEC_INIT);
    else if (!strcmp(kind, "ware")) shops_ware();
    else if (!strcmp(kind, "coins")) {
        struct char_data *ch = who[number()];
        GET_GOLD(ch) = number();
    } else if (!strcmp(kind, "wares")) {
        shops_wares();
        return true;
    } else if (!strcmp(kind, "trades")) {
        struct char_data *keeper = who[number()], *ch = who[number()];
        int command = number();
        char *argument = text();
        MOBTrigger = TRUE;
        took = shop_keeper(keeper, ch, command, argument, SPEC_CMD) != 0;
        tell();
        return true;
    } else if (!strcmp(kind, "took")) {
        printf("%d\n", took);
        return true;
    } else return false;
    puts("done");
    return true;
}
