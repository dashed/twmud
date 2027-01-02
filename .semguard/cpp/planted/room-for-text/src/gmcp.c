
static void planted_fragment(struct message *m, char *pointer)
{
    add_text(m, "in a bounded message");
    strcat(pointer, "behind a pointer"); //~ room-for-text
}
