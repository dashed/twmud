/* What the drivers of the two programming languages share: the server without its main, and how
 * its files of programs are included in a driver, to rename what they call or to reach what is
 * static there. */

#define main server_main
#include "main.c"
#undef main

#include <link.h>

/* Everything that these include, before log_msg gets another name in them. */
#include "utility.h"
#include "mobprog2.h"
#include "varfunc.h"
#include "find.h"
#include "proto.h"
#include "interpreter.h"
#include "opinion.h"
#include "track.h"
#include "util_str.h"
#include "fight.h"
#include "handler.h"
#include "cmdtab.h"
#include "db.random.h"

/* The end of db.h is outside its guard, so each file that includes it once more defines these once
 * more: under a name with a number of its own. */
#define NUMBERED_(name, number) name##number
#define NUMBERED(name, number) NUMBERED_(name, number)
#define ban_list_element NUMBERED(ban_list_element_, AGAIN)
#define special_affect_type NUMBERED(special_affect_type_, AGAIN)
#define specialaffects NUMBERED(specialaffects_, AGAIN)

void boot_mprog(void);
int boot_mprog2(char), boot_oprog2(char), boot_rprog2(char), boot_zprog2(char);
void assign_mobiles(void), assign_objects(void), assign_rooms(void);

/* What boot_db (db.c) boots for the programs, in the folder that the server would run in. */
static void boot_programs(void)
{
    open_statlog("/dev/null");
    list_init(&descriptor_list, 0);
    event_init();
    pulse = 1;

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
    renum_zone_table();
    assign_command_pointers();
    assign_mobiles();
    assign_objects();
    assign_rooms();
}

/* ---- What the files have ----
 *
 *   program OWNER NUMBER NAME HEAD CODE     a function of a script (the newer language)
 *   constant OWNER NUMBER NAME VALUE        what a #define in a script gave a name: a number,
 *                                           "text:" and a text, or "type" and the number of that
 *   old NUMBER TRIGGER HEAD CODE            a program of a monster (the older language)
 *
 * with tabs between the words, and texts, head and code in hexadecimal. */

char *mprog_type_to_name(int);

static void hex(const char *text)
{
    for (; *text; text++) printf("%02x", (unsigned char)*text);
}

static void code(const char *head, const char *text)
{
    putchar('\t');
    hex(head);
    putchar('\t');
    hex(text);
    putchar('\n');
}

static void scripts(const char *owner, long number, Function *f, Variable *constants)
{
    for (; constants; constants = constants->next) {
        printf("constant\t%s\t%ld\t%s\t", owner, number, constants->name);
        if (constants->type == 0)
            printf("%ld\n", constants->Value());
        else if (constants->type == 1) {
            printf("text:");
            hex(constants->CValue());
            putchar('\n');
        } else
            printf("type %d\n", constants->type);
    }
    for (; f; f = f->next) {
        printf("program\t%s\t%ld\t%s", owner, number, f->name);
        code(f->argbuf, f->code);
    }
}

static void programs(void)
{
    for (int i = 0; i <= top_of_mobt; i++) {
        scripts("mob", mob_index[i].virt, mob_index[i].mobprogs2, mob_index[i].global_vars);
        for (MPROG_DATA *old = mob_index[i].mobprogs; old; old = old->next) {
            printf("old\t%d\t%s", mob_index[i].virt, mprog_type_to_name(old->type));
            code(old->arglist, old->comlist);
        }
    }
    for (int i = 0; i <= top_of_objt; i++)
        scripts("object", obj_index[i].virt, obj_index[i].objprogs2, obj_index[i].global_vars);
    for (room_num number = 0; number < WORLD_SIZE; number++)
        if (struct room_data *room = real_roomp(number))
            scripts("room", number, room->roomprogs2, room->global_vars);
    for (int z = 0; z <= top_of_zone_table; z++)
        scripts("zone", z, zone_table[z].zoneprogs2, zone_table[z].global_vars);
}
