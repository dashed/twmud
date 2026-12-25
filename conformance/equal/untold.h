/* Included first by a NAME.c whose function also tells people something. What they read is nothing to a
 * proof about numbers, and it is made in C++ that is not C: templates for the texts, and a class for
 * whom an act() is about. So neither is there, in the cut and in the whole file alike. */
#include "structs.h"
#include "comm.h"
#include "utility.h"

void untold() {}

#undef sprintf
#undef strcpy
#undef strcat
#define sprintf(...) untold()
#define strcpy(to, ...) (untold(), to)
#define strcat(to, ...) (untold(), to)
#define act(...) untold()
