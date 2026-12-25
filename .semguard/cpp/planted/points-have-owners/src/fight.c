
static void planted_points(struct char_data* ch, int n)
{
    struct char_data* fresh = make_mobile(1, VIRTUAL);

    GET_HIT(ch) += n; //~ points-have-owners
    GET_MANA(ch) -= n; //~ points-have-owners
    GET_POS(ch) = POSITION_STANDING; //~ points-have-owners
    GET_GOLD(ch) += n; //~ points-have-owners
    GET_GOLD(ch) = GET_GOLD(ch) + n; //~ points-have-owners
    GET_GOLD(ch) -= n;
    GET_HIT(fresh) = n;
    heal(ch, n, GET_MAX_HIT(ch));
}
