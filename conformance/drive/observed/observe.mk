# A private copy of the ordinary patched game, with observations at the calls
# themselves. The operating system's clock and C library do not pick the input.
include Makefile

main.o $(OBJS): CFLAGS += -include history.h
comm.o: CFLAGS += -DHISTORY_READ
casino.o: CFLAGS += -DHISTORY_RAND
comm.o gmcp.o ident.o interpreter.o whod.o: CFLAGS += -DHISTORY_WRITE

observed.o: observed.cc
	$(CC) $(CFLAGS) -c -o $@ $<

history.o: lockstep.c history.h
	cc -std=gnu11 -O1 -Wall -Werror -D_GNU_SOURCE -DOBSERVED_GAME -c -o $@ $<

.PHONY: observed
observed: main.o $(OBJS) observed.o history.o
	$(LD) $(LDFLAGS) -o thievesworld $^ $(LIBRARIES) $(SYMBOLS)
