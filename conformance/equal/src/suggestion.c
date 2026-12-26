// PART commands.part: skills.c /int suggest_array\[278\]/,/10000};/
// PART search.part: skills.c /while (suggest_cmd->index/,/^  }$/
// PART permission.part: skills.c /^  if (suggest_cmd->index == suggest_array/
// WRONG one_more_command_there_is_noticed: s/485, ?486, ?487/485,486,488/

/* Only the index of the command is read. It is an int in cmdtab.h. */
struct choice { int index; };

extern "C" int cpp_suggest(int number)
{
    struct choice command;
    command.index = number;
    struct choice *suggest_cmd = &command;
    int itr = 0;
#include "commands.part"
#include "search.part"
#include "permission.part"
        return 1;
    return 0;
}
