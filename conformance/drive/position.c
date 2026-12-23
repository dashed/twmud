/* What hit points make of a character's position, without the rest of the game: this program is
 * linked with the server's own objects (compile::driver) and has nothing in it that decides a
 * position. In a build with the Rust rule those objects ask that rule, and so does this.
 *
 * Each line of its input is what one character is like:
 *
 *   the position, by its name in structs.h, or by its number if it has none, or - to leave them
 *   in the one they are in
 *   the hit points
 *   1 if they are paralysed, or 0
 *   1 if they are on a mount, or 0
 *
 * It calls update_pos in fight.c, and answers with a line of the same form, read back from the
 * character, who stays the same one from the first line to the last. */

#define main server_main
#include "main.c"
#undef main

#define POSITION(name) { #name, name }
static const struct { const char *name; int number; } positions[] = {
    POSITION(POSITION_DEAD),
    POSITION(POSITION_MORTALLYW),
    POSITION(POSITION_INCAP),
    POSITION(POSITION_STUNNED),
    POSITION(POSITION_SLEEPING),
    POSITION(POSITION_RESTING),
    POSITION(POSITION_SITTING),
    POSITION(POSITION_FIGHTING),
    POSITION(POSITION_STANDING),
    POSITION(POSITION_MOUNTED),
};
static const int count = sizeof(positions) / sizeof(positions[0]);

static struct char_data character, mount;

int main(void)
{
    char name[32];
    int i, hit, paralysed, mounted;

    while (scanf("%31s %d %d %d", name, &hit, &paralysed, &mounted) == 4) {
        if (strcmp(name, "-")) {
            for (i = 0; i < count && strcmp(name, positions[i].name); i++)
                ;
            GET_POS(&character) = i < count ? positions[i].number : atoi(name);
        }
        GET_HIT(&character) = hit;
        if (paralysed)
            SET_BIT(AFF_FLAGS(&character), AFF_PARALYSIS);
        else
            REMOVE_BIT(AFF_FLAGS(&character), AFF_PARALYSIS);
        MOUNTED(&character) = mounted ? &mount : 0;

        update_pos(&character);

        for (i = 0; i < count && GET_POS(&character) != positions[i].number; i++)
            ;
        if (i < count)
            printf("%s", positions[i].name);
        else
            printf("%d", GET_POS(&character));
        printf(" %d %d %s\n", GET_HIT(&character),
               IS_AFFECTED(&character, AFF_PARALYSIS) ? 1 : 0,
               !MOUNTED(&character) ? "0" : MOUNTED(&character) == &mount ? "1" : "?");
        fflush(stdout);
    }
    return 0;
}
