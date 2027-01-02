
struct worn_view as_worn(struct char_data *ch, int slot) //~ visible-equipment
{
    return worn_view(WORN_ITEM, OBJ_SHORT(ch->equipment[slot]));
}

bool alternate::listed_affect(struct affect_view &entry) //~ visible-equipment
{
    entry.name = spell_name(1);
    return true;
}

void show_affect(struct char_data *ch, struct char_data *to) //~ visible-equipment
{
    send_to_char(spell_name(ch->affected->type), to); //~ visible-equipment
    struct affect_view entry;
    entry.name = "armor"; //~ visible-equipment
}
