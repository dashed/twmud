
static void planted_walk(struct char_data* ch, struct char_data* to)
{
    room_num room = to->in_room;

    char_from_room(ch);
    char_to_room(ch, to->in_room); //~ where-before-leaving
    char_from_room(ch);
    char_to_room(ch, room);
}
