/* What the server does when it is asked to save a character that has not all that its save
 * has. Nothing in the game asks for that, so this program does. It is linked with the
 * server's own objects (compile::driver).
 *
 *   unplayed NAME STATE
 *
 * It runs in the game's folder, reads the save of NAME, brings the character to STATE, asks
 * for a save and prints the answer, which is 0 when there is a new one:
 *
 *   login   read as far as a login reads it before the game is entered
 *   menu    whole, and then out of the game to the menu
 *   shape   whole, and then in another shape, which has everything
 *   whole   whole */

#define main server_main
#include "main.c"
#undef main

#include "array.h"
#include "handler.h"
#include "recept.h"
#include "utility.h"

static struct descriptor_data connection;
static struct char_data shape;

int main(int argc, char **argv)
{
    const char *state = argc == 3 ? argv[2] : "";
    struct char_data *ch;

    if (argc != 3)
        return 2;
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    array_init(&character_list, 1, 1);
    assign_max_race_attributes();

    ch = LoadChar(0, argv[1], strcmp(state, "login") ? READ_ALL : READ_FIRST);
    if (!ch)
        return 3;
    ch->in_room = NOWHERE;
    if (!strcmp(state, "menu")) {
        ch->desc = &connection;
        connection.character = ch;
        extract_char(ch);
    } else if (!strcmp(state, "shape")) {
        clear_char(&shape);
        SET_BIT(shape.specials.mob_act, ACT_ISNPC | ACT_POLYSELF);
        push_character(ch, &shape);
    }
    printf("%d\n", SaveChar(ch, AUTO_RENT, FALSE));
    return 0;
}
