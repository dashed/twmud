
static void add_equipment(struct message *m, struct char_data *ch) //~ visible-equipment
{
    add_label(m, "invisible blade");
}

static void planted_names(struct message *m, struct char_data *ch)
{
    add_label(m, OBJ_SHORT(ch->equipment[WIELD])); //~ visible-equipment
    add_label(m, as_worn(ch, ch, WIELD).name);
}

static void char_appearance(struct message *m, struct char_data *ch) //~ visible-equipment
{
    add_equipment(m, ch);
    add_label(m, spell_name(ch->affected->type)); //~ visible-equipment
    add_label(m, spell_by_number(1)->name); //~ visible-equipment
    struct affect_view entry;
    entry.kind = LISTED_SPELL; //~ visible-equipment
}
