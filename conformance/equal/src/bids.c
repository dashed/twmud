// WRONG a_coin_too_few_there_is_noticed: s/price [+] 100/price + 99/
#include "act.obj1.c"

extern "C" int cpp_is_high_enough(int bid, int price)
{
    return is_high_enough(bid, price);
}
