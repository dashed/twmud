// PART shop-bill.part: shop.c /^[[:space:]]*paid .*;$/
// WRONG subtracting_a_price_there_is_noticed: s/paid [+] price/paid - price/
#include <limits.h>

extern "C" int cpp_bill(int paid, int price)
{
#include "shop-bill.part"
    return paid;
}
