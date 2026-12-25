/* Loaded into the server beside lockstep.c, and compiled with the patched headers of its own build.
 * After each pulse it says what the server knows of each connection, character and item, if that has
 * changed since the last time. src/known.rs says the same of the server in Rust.
 *
 * KNOWS   where these are in the program, in hexadecimal: character_list object_list descriptor_list
 *         mob_index obj_index room_db top_of_world
 *
 *   known c7<TAB>propann in room 3110, ...      the seventh character that it saw is this now
 *   known i9<TAB>i3120 carried by <c7>, ...     and the ninth item
 *   known c7                                    it is not there any more
 *
 * A name is that of a player, m545 for a monster and i3120 for an item.
 *
 * An item points to where it is, and is in a list there. A place that has only one of the two says so,
 * and an item in several places has them all. */

#include "config.h"
#include <link.h>
#include <map>
#include <set>
#include <stdio.h>
#include <stdlib.h>
#include <string>
#include <string.h>

#include "structs.h"
#include "db.h"
#include "comm.h"
#include "array.h"

#undef REAL /* db.h has another */
#include "interpose.h"

/* In lockstep.c: the how manieth connection has this descriptor. */
extern "C" int connection_number(int fd);

typedef std::map<std::string, std::string> Known;

static array_t *characters, *objects;
static list_head *connections;
static struct index_data **monster_kinds, **item_kinds;
static struct room_data **rooms;
static room_num *last_room;

static int range_of(struct dl_phdr_info *info, size_t, void *base)
{
    *(size_t *)base = info->dlpi_addr;
    return 1; /* the program comes first */
}

/* Something that is there gets the same number each time. */
class Numbers
{
    std::map<const void *, int> known;
    char letter;
    int last;

  public:
    Numbers(char l) : letter(l), last(0) {}

    std::string of(const void *thing)
    {
        char text[20];
        int &number = known[thing];
        if (!number) number = ++last;
        snprintf(text, sizeof text, "%c%d", letter, number);
        return text;
    }

    /* As it is written in a line about something else. */
    std::string in_a_line(const void *thing) const
    {
        std::map<const void *, int>::const_iterator there = known.find(thing);
        if (!thing) return "nobody";
        if (there == known.end()) return "somebody gone";
        char text[20];
        snprintf(text, sizeof text, "<%c%d>", letter, there->second);
        return text;
    }

    void keep(const std::set<const void *> &there)
    {
        for (std::map<const void *, int>::iterator i = known.begin(); i != known.end();)
            if (there.count(i->first))
                ++i;
            else
                known.erase(i++);
        for (std::set<const void *>::const_iterator i = there.begin(); i != there.end(); ++i) of(*i);
    }
};

static Numbers people('c'), things('i');

typedef std::multiset<std::string> Places;
/* In which lists each item is. */
static std::map<const struct obj_data *, Places> listed;

static std::string text(const char *format, long number)
{
    char line[80];
    snprintf(line, sizeof line, format, number);
    return line;
}

static std::string name(const struct char_data *ch)
{
    if (!ch) return "nobody";
    if (IS_NPC(ch))
        return text("m%ld", ch->nr < 0 ? -1 : (*monster_kinds)[ch->nr].virt);
    std::string name = ch->player.name ? ss_data(ch->player.name) : "?";
    for (size_t i = 0; i < name.size(); i++) name[i] = tolower(name[i]);
    return name;
}

static std::string name(const struct obj_data *obj)
{
    return text("i%ld", obj->item_number < 0 ? -1 : (*item_kinds)[obj->item_number].virt);
}

static std::string known(struct char_data *ch)
{
    std::string line = name(ch) + text(" in room %ld", ch->in_room);
    line += text(", position %ld", GET_POS(ch));
    line += text(", %ld hit points", GET_HIT(ch));
    line += text(", %ld mana", GET_MANA(ch));
    line += text(", %ld movement", GET_MOVE(ch));
    line += text(", %ld gold", GET_GOLD(ch));
    line += ", follows " + people.in_a_line(ch->master);
    line += ", fights " + people.in_a_line(ch->specials.fighting);
    std::multiset<std::string> effects;
    for (struct affected_type *a = ch->affected; a; a = a->next)
        effects.insert(text(" %ld:", a->type) + text("%ld:", a->duration) +
                       text("%ld:", a->modifier) + text("%ld", a->location));
    line += ", effects";
    for (std::multiset<std::string>::iterator i = effects.begin(); i != effects.end(); ++i)
        line += *i;
    return line;
}

static void list(const struct obj_data *first, const std::string &place)
{
    /* A list that goes round has no end. */
    for (int most = 100000; first && most; first = first->next_content, most--)
        listed[first].insert(place);
}

static std::string known(struct obj_data *obj)
{
    Places points, lists = listed[obj];
    if (obj->in_room != NOWHERE) points.insert(text("in room %ld", obj->in_room));
    if (obj->carried_by) points.insert("carried by " + people.in_a_line(obj->carried_by));
    if (obj->equipped_by)
        points.insert("worn by " + people.in_a_line(obj->equipped_by) + text(" at %ld", obj->eq_pos));
    if (obj->in_obj) points.insert("inside " + things.in_a_line(obj->in_obj));
    std::string all;
    for (Places::iterator i = points.begin(); i != points.end(); ++i) {
        Places::iterator there = lists.find(*i);
        all += (all.empty() ? " " : " and ") + *i;
        if (there == lists.end())
            all += " but not in the list";
        else
            lists.erase(there);
    }
    for (Places::iterator i = lists.begin(); i != lists.end(); ++i)
        all += (all.empty() ? " " : " and ") + *i + " by the list";
    return name(obj) + (all.empty() ? " nowhere" : all);
}

static std::string known(struct descriptor_data *d)
{
    /* As `At` in game/src/session/mod.rs names them. */
    switch (d->connected) {
    case CON_PLYNG:
        return "Playing " + name(d->character);
    case CON_SLCT:
        return "Menu";
    default:
        return "neither at the menu nor in the game";
    }
}

static std::set<const void *> all(array_t *list)
{
    std::set<const void *> there;
    for (int i = list->first; i < list->last; i++)
        if (list->elements[i]) there.insert(list->elements[i]);
    return there;
}

extern "C" void say_what_is_known(FILE *out)
{
    static Known last;
    if (!characters) {
        size_t base = 0;
        unsigned long at[7];
        const char *where = getenv("KNOWS");
        if (!where || sscanf(where, "%lx %lx %lx %lx %lx %lx %lx", at, at + 1, at + 2, at + 3, at + 4,
                             at + 5, at + 6) != 7)
            return;
        dl_iterate_phdr(range_of, &base);
        characters = (array_t *)(base + at[0]);
        objects = (array_t *)(base + at[1]);
        connections = (list_head *)(base + at[2]);
        monster_kinds = (struct index_data **)(base + at[3]);
        item_kinds = (struct index_data **)(base + at[4]);
        rooms = (struct room_data **)(base + at[5]);
        last_room = (room_num *)(base + at[6]);
    }
    std::set<const void *> here = all(characters), items = all(objects);
    people.keep(here);
    things.keep(items);
    listed.clear();
    for (room_num i = 0; i <= *last_room; i++)
        if (rooms[i]) list(rooms[i]->contents, text("in room %ld", i));
    typedef std::set<const void *>::iterator Each;
    for (Each i = here.begin(); i != here.end(); ++i) {
        const struct char_data *ch = (const struct char_data *)*i;
        list(ch->carrying, "carried by " + people.in_a_line(ch));
        for (int slot = 0; slot < MAX_WEAR; slot++)
            if (ch->equipment[slot])
                listed[ch->equipment[slot]].insert("worn by " + people.in_a_line(ch) + text(" at %ld", slot));
    }
    for (Each i = items.begin(); i != items.end(); ++i)
        list(((const struct obj_data *)*i)->contains, "inside " + things.in_a_line(*i));

    Known now;
    for (Each i = here.begin(); i != here.end(); ++i) now[people.of(*i)] = known((struct char_data *)*i);
    for (Each i = items.begin(); i != items.end(); ++i) now[things.of(*i)] = known((struct obj_data *)*i);
    for (list_element *e = connections->first; e; e = e->next) {
        struct descriptor_data *d = (struct descriptor_data *)e;
        now[text("s%ld", connection_number(d->descriptor))] = known(d);
    }
    for (Known::iterator i = last.begin(); i != last.end(); ++i)
        if (!now.count(i->first)) fprintf(out, "known %s\n", i->first.c_str());
    for (Known::iterator i = now.begin(); i != now.end(); ++i)
        if (!last.count(i->first) || last[i->first] != i->second)
            fprintf(out, "known %s\t%s\n", i->first.c_str(), i->second.c_str());
    last.swap(now);
}
