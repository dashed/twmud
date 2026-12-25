
/* A name for a list that a member of a class changes, and one for what a macro writes. */
struct planted_list
{
    struct char_data* first;
    void leave(struct char_data* ch)
    {
	ch->next_in_room = 0; //~ fields-have-owners
    }
};

static void planted_field(struct char_data* ch, struct char_data* other)
{
    ch->specials.fighting = other; //~ fields-have-owners
    (*ch).specials.attackers++; //~ fields-have-owners
    MOUNTED(ch) = 0; //~ fields-have-owners
    ch->equipment[WIELD] = 0; //~ fields-have-owners
    auction->item = 0; //~ fields-have-owners
    GET_GGOLD(2) = 0; //~ fields-have-owners
    ch->specials.timer = 0;
    node->item = other;
    set_fighting(ch, other);
}
