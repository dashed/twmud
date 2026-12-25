
static void planted_stop(struct char_data* ch)
{
    int* numbers;

    assert(ch); //~ nothing-stops-the-game
    if (!ch->desc)
	abort(); //~ nothing-stops-the-game
    if (IS_NPC(ch))
	exit(1); //~ nothing-stops-the-game
    CREATE(numbers, int, 3);
}
