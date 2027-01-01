// PART affect-any.part: handler.c /^bool affected_by_spell(/,/^}/
// PART affect-join.part: handler.c /^void affect_join(/,/^}/
// WRONG wrong_spell_found_there_is_noticed any_of_finds_the_same: s/hjp->type == skill/hjp->type == skill + 1/
// WRONG half_time_forgotten_there_is_noticed join_combines_the_same: s/if \(avg_dur\)/if (0)/
#include "structs.h"
#include "utils.h"

struct cpp_effect {
    short of;
    short left;
    signed char on;
    long by;
    long flags;
};

static struct affected_type cpp_joined_node;

void affect_remove(struct char_data *ch, struct affected_type *af)
{
    struct affected_type *hjp;

    if (ch->affected == af) {
	ch->affected = af->next;
	return;
    }
    for (hjp = ch->affected; hjp && hjp->next != af; hjp = hjp->next)
	;
    if (hjp)
	hjp->next = af->next;
}

void affect_to_char(struct char_data *ch, struct affected_type *af)
{
    cpp_joined_node = *af;
    cpp_joined_node.next = ch->affected;
    ch->affected = &cpp_joined_node;
}

#include "affect-any.part"
#include "affect-join.part"

static void build_list(struct char_data *ch, struct affected_type *nodes,
		       const struct cpp_effect *items, int len)
{
    ch->affected = 0;
    /* items[0] is the newest (head of ch->affected), matching Effects::list(). */
    for (int i = len - 1; i >= 0; i--) {
	nodes[i].type = items[i].of;
	nodes[i].duration = items[i].left;
	nodes[i].location = items[i].on;
	nodes[i].modifier = items[i].by;
	nodes[i].bitvector = items[i].flags;
	nodes[i].next = ch->affected;
	ch->affected = &nodes[i];
    }
}

extern "C" bool cpp_affected_by_spell(const struct cpp_effect *items, int len, short skill)
{
    ANYBODY(ch);
    struct affected_type nodes[3];

    build_list(ch, nodes, items, len);
    return affected_by_spell(ch, skill);
}

extern "C" int cpp_affect_join(const struct cpp_effect *items, int len,
			       const struct cpp_effect *added,
			       bool avg_dur, bool avg_mod,
			       struct cpp_effect *out)
{
    ANYBODY(ch);
    struct affected_type nodes[3];
    struct affected_type af;
    struct affected_type *cur;
    int count = 0;

    build_list(ch, nodes, items, len);
    af.type = added->of;
    af.duration = added->left;
    af.location = added->on;
    af.modifier = added->by;
    af.bitvector = added->flags;
    af.next = 0;

    affect_join(ch, &af, avg_dur, avg_mod);

    for (cur = ch->affected; cur && count < 4; cur = cur->next) {
	out[count].of = cur->type;
	out[count].left = cur->duration;
	out[count].on = cur->location;
	out[count].by = cur->modifier;
	out[count].flags = cur->bitvector;
	count++;
    }
    return count;
}
