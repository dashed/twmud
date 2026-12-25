/* Random numbers that are inputs of a proof, and between which two each was asked for: `Chance` in
 * src/chance.rs, which is told as well how many there are. */
struct chance {
    int so_many;
    int draws[DRAWS], from[DRAWS], to[DRAWS];
};

struct chance *drawn;

int number(int from, int to)
{
    int i = drawn->so_many++;

    if (i >= DRAWS) return 0;
    drawn->from[i] = from;
    drawn->to[i] = to;
    return drawn->draws[i];
}
