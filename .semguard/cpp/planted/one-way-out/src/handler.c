
static void planted_room(struct room_data *room, struct spevent_type *spell)
{
    completely_cleanout_room(room); //~ one-way-out
    spevent_remove_all_room(room); //~ one-way-out
    leave_rooms(spell); //~ one-way-out
    room_remove(room->number);
}

static void planted_end(struct char_data* ch, struct obj_data* obj)
{
    struct char_data* read = LoadChar(0, "planted", READ_ALL);

    free_obj(obj); //~ one-way-out
    raw_kill(ch); //~ one-way-out
    release_char(ch); //~ one-way-out
    free_char(ch); //~ one-way-out
    free_char(read);
    extract_obj(obj);
    extract_char(ch);
}

static void boot_players(struct char_data *somebody)
{
    struct char_data *copy;
    while ((copy = ReadPlayer(directory, flags))) {
        free_char(copy);
        free_char(somebody); //~ one-way-out
    }
}

static void ReadPlayer(struct char_data *somebody)
{
    struct char_data *copy;
    copy = blank_for_list();
    free_char(copy);
    free_char(somebody); //~ one-way-out
}

static void spell_enforest(struct spevent_type *se, struct room_data *room)
{
    spevent_start(se); //~ one-way-out
    spevent_wait_for_others(se, room);
}
