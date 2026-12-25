
static void planted_move(struct char_data* ch, struct obj_data* obj, struct obj_data* bag,
			 struct owed* what)
{
    struct obj_data* fresh = make_object(1, VIRTUAL);

    char_to_room(ch, 3001); //~ leave-before-coming
    obj_from_char(bag);
    obj_to_char(obj, ch); //~ leave-before-coming
    equip_char(ch, obj, WIELD); //~ leave-before-coming
    obj_to_room(bag, 3001);
    obj_to_obj(fresh, bag);
    obj_to_char(unequip_char(ch, WIELD), ch);
    obj_to_char(take_what_waits(what), ch);
    obj_to_char(what->item, ch); //~ leave-before-coming
}
