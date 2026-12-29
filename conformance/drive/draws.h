/* The C++ comparison drivers need the draws of the GNU C library, including
 * at zero and the two seeds whose signed values are multiples of 2^31 - 1.
 * Check this stream against the library in random.c. Only the Mac drivers
 * use it for the game. */
#ifndef TWMUD_COMPARISON_DRAWS_H
#define TWMUD_COMPARISON_DRAWS_H

#include <stdint.h>
#include <stdlib.h>

class ComparisonDraws {
    uint32_t words[31];
    unsigned at;

public:
    explicit ComparisonDraws(unsigned seed) : at(3)
    {
        /* Start with the signed seed. The product fits in 64 bits. */
        int64_t word = seed ? seed : 1;
        if (word > INT32_MAX)
            word -= INT64_C(1) << 32;
        for (unsigned i = 0; i < 31; ++i) {
            words[i] = (uint32_t)word;
            word = word * 16807 % INT32_MAX;
            if (word < 0)
                word += INT32_MAX;
        }
        for (unsigned i = 0; i < 10 * 31; ++i)
            draw();
    }

    long draw()
    {
        words[at] += words[(at + 31 - 3) % 31];
        long answer = words[at] >> 1;
        at = (at + 1) % 31;
        return answer;
    }
};

#ifdef __APPLE__
static ComparisonDraws &comparison_draws(void)
{
    static ComparisonDraws stream(1);
    return stream;
}

void srandom(unsigned seed) { comparison_draws() = ComparisonDraws(seed); }
long random(void) { return comparison_draws().draw(); }
#endif

#endif
