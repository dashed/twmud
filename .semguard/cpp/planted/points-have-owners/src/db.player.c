
static void planted_read_hits(struct char_data *ch, int saved)
{
    GET_HIT(ch) = saved; //~ points-have-owners
    limit_saved_hits(ch);
}
