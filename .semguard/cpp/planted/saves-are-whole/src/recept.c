
static void planted_save(struct char_data* ch, const char* how)
{
    hero_entry entry;
    entry.read(ch);
    is_known(entry); //~ saves-are-whole
    FILE* fp = fopen(GET_IDENT(ch), "wb"); //~ saves-are-whole

    fp = freopen(GET_IDENT(ch), how, fp); //~ saves-are-whole
    rename("planted.tmp", "planted"); //~ saves-are-whole
    remove("planted.tmp"); //~ saves-are-whole
    fp = fopen(GET_IDENT(ch), "rb");
    fp = fopen("planted.log", "a");
}
