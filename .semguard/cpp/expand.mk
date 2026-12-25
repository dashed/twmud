# Lets the compiler work out the macros and conditions of all that the server is built from: the Makefile
# in this directory knows which files these are, and with what flags. Each NAME.c gives NAME.i.
include Makefile

expanded: main.i $(OBJS:.o=.i)

# MIN and MAX use __typeof__, which semguard cannot read as a type; -C keeps `// semguard: -RULE -- WHY`.
%.i: %.c
	$(CC) $(CFLAGS) -w -E -C '-D__typeof__(x)=auto' $< -o $@
