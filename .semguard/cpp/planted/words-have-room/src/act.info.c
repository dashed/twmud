
static void planted_word(struct char_data* ch, char* argument)
{
    char small[254], fits[MAX_INPUT_LENGTH], enough[255];

    argument = one_argument(argument, small); //~ words-have-room
    half_chop(argument, fits, small); //~ words-have-room
    half_chop(argument, fits, enough);
    only_argument(argument, fits);
}
