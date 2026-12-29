# Links DRIVER, a program that includes main.c, with the objects of the server that was built
# in this directory: see compile::driver. The server's own Makefile knows which they are.
# Another file of the server that DRIVER includes is left out of them. The clock of clock.c comes with
# each of them.
include Makefile

INCLUDED = $(patsubst %.c,%.o,$(shell sed -n 's/^\#include "\([A-Za-z0-9_.]*\.c\)"$$/\1/p' $(DRIVER)))

# A driver ends at the first index beyond a list whose length the compiler knows, and says where. Its own lists
# are as long as its tests need, and nothing else notices when a scene wants more.
IN_BOUNDS = -fsanitize=bounds -fno-sanitize-recover=bounds

# The directory comes last: the server has a limits.h, and a header of the system or of C++ wants its
# own. (With -iquote it finds that of the server too, since GCC's goes on to the "next" one.)
driver:
	$(CC) $(CFLAGS) $(IN_BOUNDS) -idirafter . -c -o $(PROGRAM).o $(DRIVER)
	$(CC) $(CFLAGS) -c -o $(PROGRAM)-clock.o $(dir $(DRIVER))clock.c
	$(CC) $(CFLAGS) -DTW_DRIVER_MICROSECONDS -c -o $(PROGRAM)-stamp.o $(dir $(DRIVER))clock.c
ifeq (,$(filter -fsyntax-only,$(CC) $(CFLAGS)))
	$(AR) rcs $(PROGRAM)-clock.a $(PROGRAM)-clock.o $(PROGRAM)-stamp.o
	$(LD) $(LDFLAGS) $(IN_BOUNDS) -o $(PROGRAM) $(PROGRAM).o $(filter-out $(INCLUDED),$(OBJS)) $(PROGRAM)-clock.a $(LIBRARIES)
endif
