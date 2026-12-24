/* Who reads something in a small land, and what: for a driver that has land.h. It hands `connect C` to
 * listeners_connect(), and calls listeners_forget() for a new land. */

static int connections;
static struct descriptor_data *connection[MOST];
/* Who that is, also after they have left. */
static int listener[MOST];

static void listeners_forget(void)
{
    list_init(&descriptor_list, 0);
    connections = 0;
}

/* They read from now on. */
static void listeners_connect(void)
{
    struct descriptor_data *d;

    CREATE(d, struct descriptor_data, 1);
    listener[connections] = number();
    d->character = who[listener[connections]];
    d->connected = CON_PLYNG;
    d->character->desc = d;
    list_push(&descriptor_list, &d->link);
    connection[connections++] = d;
}

/* A line for each text since the last time: read C "TEXT", in hexadecimal. */
static void listeners_print(void)
{
    for (int c = 0; c < connections; c++) {
        struct txt_q *queue = &connection[c]->output;

        for (struct txt_block *block = queue->head; block; block = block->next) {
            /* check_peaceful sends lightning's victims a text without a letter. */
            if (!*block->text) continue;
            printf("read %d ", listener[c]);
            put_text(block->text);
            putchar('\n');
        }
        queue->head = queue->tail = 0;
    }
}
