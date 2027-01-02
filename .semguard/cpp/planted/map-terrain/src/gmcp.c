
static void planted_terrain(struct message *m, struct char_data *ch, struct room_data *rp)
{
    const char *always = terrain_name(rp); //~ map-terrain
    const char *visible = room_number(m, ch, rp) ? terrain_name(rp) : NULL;
}

static void do_terrain(struct room_data *rp) //~ map-terrain
{
    sector_name(rp);
}
