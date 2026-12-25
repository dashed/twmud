
static void planted_text(struct char_data* ch, char* to, char parameter[80])
{
    char buf[80], word[80];
    char* behind = buf;
    int n;

    sprintf(to, "%s", GET_NAME(ch)); //~ room-for-text
    strcpy(parameter, GET_NAME(ch)); //~ room-for-text
    strcat(behind, GET_NAME(ch)); //~ room-for-text
    sprintf(buf + strlen(buf), "%s", GET_NAME(ch)); //~ room-for-text
    sscanf(to, "%d %s", &n, word); //~ room-for-text
    sscanf(to, "%d %79s", &n, word);
    strcpy(buf, GET_NAME(ch));
    snprintf(behind, sizeof(buf), "%s", GET_NAME(ch));
}
