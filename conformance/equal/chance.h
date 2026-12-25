/* Random numbers that are inputs of a proof, and between which two each was asked for: `Chance` in
 * src/chance.rs, which is told as well how many there are. The server has two generators, and what
 * comes from which is part of the game. */
struct chance {
    int so_many;
    int draws[DRAWS], from[DRAWS], to[DRAWS], second[DRAWS];
};

struct chance *drawn;

int draws_one(int from, int to, int second)
{
    int i = drawn->so_many++;

    if (i >= DRAWS) return 0;
    drawn->from[i] = from;
    drawn->to[i] = to;
    drawn->second[i] = second;
    return drawn->draws[i];
}

int number(int from, int to)
{
    return draws_one(from, to, 0);
}

int number_range(int from, int to)
{
    return to <= from ? from : draws_one(from, to, 1);
}

/* In xrand.c. `percent` in utility.c asks it. */
int number_percent(void)
{
    return number_range(1, 100);
}
