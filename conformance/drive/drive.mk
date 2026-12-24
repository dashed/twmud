# Links DRIVER, a program that includes main.c, with the objects of the server that was built
# in this directory: see compile::driver. The server's own Makefile knows which they are.
# Another file of the server that DRIVER includes is left out of them.
include Makefile

INCLUDED = $(patsubst %.c,%.o,$(shell sed -n 's/^\#include "\([A-Za-z0-9_.]*\.c\)"$$/\1/p' $(DRIVER)))

driver:
	$(CC) $(CFLAGS) -I. -c -o $(PROGRAM).o $(DRIVER)
	$(LD) $(LDFLAGS) -o $(PROGRAM) $(PROGRAM).o $(filter-out $(INCLUDED),$(OBJS)) $(LIBRARIES)
