# Links DRIVER, a program that includes main.c, with the objects of the server that was built
# in this directory: see compile::driver. The server's own Makefile knows which they are.
include Makefile

driver:
	$(CC) $(CFLAGS) -I. -c -o $(PROGRAM).o $(DRIVER)
	$(LD) $(LDFLAGS) -o $(PROGRAM) $(PROGRAM).o $(OBJS) $(LIBRARIES)
