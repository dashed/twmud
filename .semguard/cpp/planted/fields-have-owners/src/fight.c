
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
    ch->aimed = 0; //~ fields-have-owners
    (*ch).specials.attackers++; //~ fields-have-owners
    MOUNTED(ch) = 0; //~ fields-have-owners
    ch->equipment[WIELD] = 0; //~ fields-have-owners
    auction->item = 0; //~ fields-have-owners
    GET_GGOLD(2) = 0; //~ fields-have-owners
    ch->specials.timer = 0;
    node->item = other;
    set_fighting(ch, other);
}

static void do_dup(struct char_data *copy, struct char_data *other)
{
    copy->player.short_descr = ss_share(other->player.short_descr); //~ fields-have-owners
    copy->player.level[0] = 4;
}
static void clone_mobile(struct char_data *copy)
{
    copy->player.name = 0; //~ fields-have-owners
}

static void planted_origin(struct spevent_type *se, struct room_data *room)
{
    se->follows_caster = TRUE; //~ fields-have-owners
    spevent_origin(se, room);
}

static void planted_writer(struct descriptor_data *d, char **text, struct char_data *ch)
{
    d->room_writer = ch; //~ fields-have-owners
    begin_text(d, text, 50, ch);
}
