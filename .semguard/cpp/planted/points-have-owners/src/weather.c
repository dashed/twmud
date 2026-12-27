
static void planted_storm(struct char_data *victim, int loss)
{
    GET_HIT(victim) -= loss; //~ points-have-owners
    hurt_by_weather(victim, loss);
}
