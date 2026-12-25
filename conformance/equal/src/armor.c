// WRONG one_wrong_share_there_is_noticed: s/3 ?\* ?ch/4*ch/
/* Something is worn there: raw_equip has just put it on. */
#define NDEBUG
#include "handler.c"

extern "C" int cpp_armor(sbyte kind, int value, int place)
{
    ANYBODY(who);
    extern struct obj_data anything;

    GET_ITEM_TYPE(&anything) = kind;
    anything.obj_flags.value[0] = value;
    who->equipment[place] = &anything;
    return apply_ac(who, place);
}
