
static void planted_send(struct descriptor_data* d)
{
    write(d->descriptor, "planted", 7); //~ one-way-to-a-connection
    write_to_descriptor(d->descriptor, "planted");
}
