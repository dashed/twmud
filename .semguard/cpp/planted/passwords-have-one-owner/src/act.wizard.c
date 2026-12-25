
static void planted_password(struct char_data* ch, const char* typed)
{
    if (!strcmp(crypt(typed, ch->pwd), ch->pwd)) //~ passwords-have-one-owner
	send_to_char("planted", ch);
}
