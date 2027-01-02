
struct worn_view as_worn(struct char_data *ch, int slot) //~ visible-equipment
{
    return worn_view(WORN_ITEM, OBJ_SHORT(ch->equipment[slot]));
}
