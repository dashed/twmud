/* Whom and what a name means in the C++ server: this program is linked with the server's own objects
 * (compile::driver) and calls the functions of find.c and util_str.c. land.h lays out who and what is
 * where.
 *
 *   named NAME NAMES             isname: 1 or 0
 *   first NAMES                  fname, as a text
 *   number WORD                  get_number, and what it leaves of the word
 *   asked WORD                   how the commands that take more than one thing read it: "all", "every",
 *                                "one" or a number, and what is left of the word
 *   FUNCTION FINDER WORD         one that has a finder, as in finds() and for generic_find with the
 *                                bits after it: the number of the character or the item, or -1
 *   get_obj_in_list_vis FINDER WORD PLACE N
 *                                a list as in the request "put"
 *   FUNCTION WORD ...            one without a finder, as in unseen() */

#define main server_main
#include "main.c"
#undef main

#include "land.h"

struct obj_data *get_object_in_equip_vis(struct char_data *ch, const char *arg,
                                         struct obj_data *equipment[], int *j);
int which_number_mobile(struct char_data *ch, struct char_data *mob);

/* The functions write in the word. */
static char *copy(const char *text)
{
    static char copies[4][MAX_STRING_LENGTH * 2];
    static int next;
    next = (next + 1) % 4;
    return strcpy(copies[next], text);
}

static struct obj_data *list(void)
{
    char *place = word();
    long n = number();
    if (!strcmp(place, "room")) return room_db[FIRST_ROOM + n]->contents;
    if (!strcmp(place, "carried")) return who[n]->carrying;
    if (!strcmp(place, "inside")) return what[n]->contains;
    fprintf(stderr, "there is no list %s\n", place);
    exit(2);
}

static void asked(char *name)
{
    char left[MAX_INPUT_LENGTH];
    int count;

    /* in the order in which do_get, do_drop and do_give ask */
    if (!str_cmp(name, "all")) printf("[\"all\",\"\"]\n");
    else if (getall(name, left)) {
        printf("[\"every\",");
        put_text(left);
        printf("]\n");
    } else if ((count = getabunch(name, left))) {
        printf("[%d,", count);
        put_text(left);
        printf("]\n");
    } else {
        printf("[\"one\",");
        put_text(name);
        printf("]\n");
    }
}

static bool words(char *kind)
{
    if (!strcmp(kind, "named")) {
        char *name = copy(text());
        printf("%d\n", isname(name, text()));
    } else if (!strcmp(kind, "first")) {
        put_text(fname(text()));
        putchar('\n');
    } else if (!strcmp(kind, "number")) {
        char *name = copy(text());
        int n = get_number(&name);
        printf("[%d,", n);
        put_text(name);
        printf("]\n");
    } else if (!strcmp(kind, "asked")) asked(copy(text()));
    else return false;
    return true;
}

static bool unseen(char *kind)
{
    int found;
    if (!strcmp(kind, "get_char")) found = character(get_char(copy(text())));
    else if (!strcmp(kind, "get_obj")) found = item(get_obj(copy(text())));
    else if (!strcmp(kind, "find_player_in_world"))
        found = character(find_player_in_world(copy(text())));
    else if (!strcmp(kind, "get_char_room")) {
        char *name = copy(text());
        found = character(get_char_room(name, FIRST_ROOM + number()));
    } else if (!strcmp(kind, "get_obj_in_list")) {
        char *name = copy(text());
        found = item(get_obj_in_list(name, list()));
    } else if (!strcmp(kind, "which_number_mobile")) found = which_number_mobile(0, who[number()]);
    else return false;
    printf("%d\n", found);
    return true;
}

static bool finds(char *kind)
{
    struct char_data *ch = who[number()];
    char *name = copy(text());
    int found, slot;

    if (!strcmp(kind, "get_char_room_vis")) found = character(get_char_room_vis(ch, name));
    else if (!strcmp(kind, "get_char_vis_world"))
        found = character(get_char_vis_world(ch, name, 0));
    else if (!strcmp(kind, "get_char_vis")) found = character(get_char_vis(ch, name));
    else if (!strcmp(kind, "get_obj_in_list_vis"))
        found = item(get_obj_in_list_vis(ch, name, list()));
    else if (!strcmp(kind, "get_obj_vis_accessible"))
        found = item(get_obj_vis_accessible(ch, name));
    else if (!strcmp(kind, "get_obj_in_equip_vis")) {
        found = item(get_obj_in_equip_vis(ch, name));
        /* act.info.c has one more of its own. */
        if (item(get_object_in_equip_vis(ch, name, ch->equipment, &slot)) != found) found = -3;
    } else if (!strcmp(kind, "get_obj_vis_world")) found = item(get_obj_vis_world(ch, name, 0));
    else if (!strcmp(kind, "get_obj_vis")) found = item(get_obj_vis(ch, name));
    else if (!strcmp(kind, "generic_find")) {
        /* It sets neither if there is no word in the text. */
        struct char_data *person = 0;
        struct obj_data *thing = 0;
        int bits = generic_find(name, number(), ch, &person, &thing);
        printf("[%d,%d,%d]\n", bits, character(person), item(thing));
        return true;
    } else return false;
    printf("%d\n", found);
    return true;
}

static bool obey(char *kind) { return words(kind) || unseen(kind) || finds(kind); }

int main(void) { return land_serve(obey); }
