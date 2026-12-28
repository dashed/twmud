//! The running total that a keeper says after a purchase in shopping_buy.

use game::shops::total;

unsafe extern "C" {
    fn cpp_bill(paid: i32, price: i32) -> i32;
}

fn one_price(bill: impl Fn(u32, u32) -> u32) {
    let (paid, price): (u32, u32) = (kani::any(), kani::any());
    let shown = bill(paid, price);
    let sum = u64::from(paid) + u64::from(price);

    // The bill starts at zero and the shop charges only nonnegative int prices.
    if let (Ok(paid), Ok(price)) = (i32::try_from(paid), i32::try_from(price)) {
        let there = unsafe { cpp_bill(paid, price) };
        kani::cover!(sum == i32::MAX as u64, "exactly enough room");
        kani::cover!(
            paid == 1_600_000_000 && price == 800_000_000,
            "a keeper pays for the same lamp a third time"
        );
        assert!(i64::from(there) == i64::from(shown));
    }
    assert!(u64::from(shown) == sum.min(i32::MAX as u64));
}

#[kani::proof]
fn one_price_fits_the_message() {
    one_price(total);
}

#[kani::proof]
#[kani::should_panic]
fn keeping_the_unsigned_total_here_is_noticed() {
    one_price(u32::saturating_add);
}
