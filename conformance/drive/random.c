/* The random numbers of the server: this program is linked with the server's own objects
 * (compile::driver), among them util_num.c and xrand.c, and with the C library that the server
 * runs with. It reads a command from each line, and answers with numbers in one line:
 *
 *   seed NUMBER TIME     srandom with this number, and init_mm at this Unix time
 *   library COUNT        so many numbers from random
 *   drivers SEED COUNT  so many draws for comparisons on a Mac
 *   second COUNT         so many from number_mm
 *   number FROM TO       number
 *   dice COUNT SIDES     dice
 *   range FROM TO        number_range
 *   percent              percent
 */

#define main server_main
#include "main.c"
#undef main
#include "draws.h"

#ifndef __THROW
#define __THROW
#endif

int number_mm(void);
int number_range(int from, int to);

static long now;

/* init_mm calls this instead of the C library's. */
#ifdef __GLIBC__
int gettimeofday(struct timeval *__restrict out, void *__restrict zone) __THROW
#else
int gettimeofday(struct timeval *out, void *zone)
#endif
{
    out->tv_sec = now;
    out->tv_usec = 0;
    return 0;
}

int main(void)
{
    char line[128], command[16];
    long a, b;

    for (; fgets(line, sizeof(line), stdin); fflush(stdout)) {
        a = b = 0;
        if (sscanf(line, "%15s %ld %ld", command, &a, &b) < 1)
            return 2;
        if (!strcmp(command, "seed")) {
            srandom((unsigned)a);
            now = b;
            init_mm();
            printf("done");
        } else if (!strcmp(command, "library")) {
            for (; a > 0; a--)
                printf("%ld ", random());
        } else if (!strcmp(command, "drivers")) {
            ComparisonDraws draws((unsigned)a);
            for (; b > 0; b--)
                printf("%ld ", draws.draw());
        } else if (!strcmp(command, "second")) {
            for (; a > 0; a--)
                printf("%d ", number_mm());
        } else if (!strcmp(command, "number")) {
            printf("%d", number(a, b));
        } else if (!strcmp(command, "dice")) {
            printf("%d", dice(a, b));
        } else if (!strcmp(command, "range")) {
            printf("%d", number_range(a, b));
        } else if (!strcmp(command, "percent")) {
            printf("%d", percent());
        } else {
            return 2;
        }
        printf("\n");
    }
    return 0;
}
