# Links DRIVER, a program that includes main.c, with the objects of the server that was built
# in this directory: see compile::driver. The server's own Makefile knows which they are.
# Another file of the server that DRIVER includes is left out of them. The clock of clock.c comes with
# each of them.
include Makefile

INCLUDED = $(patsubst %.c,%.o,$(shell sed -n 's/^\#include "\([A-Za-z0-9_.]*\.c\)"$$/\1/p' $(DRIVER)))

# The directory comes last: the server has a limits.h, and a header of the system or of C++ wants its
# own. (With -iquote it finds that of the server too, since GCC's goes on to the "next" one.)
driver:
	$(CC) $(CFLAGS) -idirafter . -c -o $(PROGRAM).o $(DRIVER)
	$(CC) $(CFLAGS) -c -o $(PROGRAM)-clock.o $(dir $(DRIVER))clock.c
	$(LD) $(LDFLAGS) -o $(PROGRAM) $(PROGRAM).o $(PROGRAM)-clock.o $(filter-out $(INCLUDED),$(OBJS)) $(LIBRARIES)
