/* Shared by duels and combat. One variable on the body just as in SetVar. */
Variable *get_mob_var(struct char_data *ch, char *name);

static Variable *team_variable(struct char_data *ch)
{
    char name[] = "ctf_team";
    Variable *team = get_mob_var(ch, name);
    if (!team) {
        team = new Variable;
        team->SetName(name);
        team->next = ch->player.vars;
        ch->player.vars = team;
    }
    return team;
}
