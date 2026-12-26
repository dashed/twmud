//! Which bids count, and which prices somebody may ask: `is_high_enough` in act.obj1.c, and `bid` and
//! `Asked::typed` in Rust, for every number that somebody can type.

use rules::auction::{Asked, bid};
use rules::gold::MOST;

unsafe extern "C" {
    fn cpp_is_high_enough(bid: i32, price: i32) -> i32;
}

fn counts_there(bid: i32, price: i32) -> bool {
    unsafe { cpp_is_high_enough(bid, price) != 0 }
}

/// Whoever bids has all the gold that fits into a purse. That they have so much is asked later, there too.
fn the_same_bids_count(rule: impl Fn(i32, u32) -> bool) {
    let (number, price): (i32, i32) = (kani::any(), kani::any());
    kani::assume(price >= 0);
    let counts = counts_there(number, price);
    assert!(rule(number, price as u32) == counts);
    kani::cover!(counts && number == i32::MAX, "the highest bid");
    kani::cover!(!counts && number > price, "too little more");
    kani::cover!(!counts && number < 0, "less than nothing");
}

#[kani::proof]
fn a_bid_counts_in_both() {
    the_same_bids_count(|number, price| bid(number, price, MOST).is_ok());
}

#[kani::proof]
#[kani::should_panic]
fn a_coin_too_few_here_is_noticed() {
    the_same_bids_count(|number, price| bid(number.saturating_add(1), price, MOST).is_ok());
}

/// `minbet < 0 || !is_high_enough(MOST_GOLD, minbet)` is what `do_auction` refuses.
#[kani::proof]
fn a_price_may_be_asked_in_both() {
    let number: i32 = kani::any();
    let may_be = number >= 0 && counts_there(i32::MAX, number);
    assert!(Asked::typed(number).is_some() == may_be);
    kani::cover!(may_be && number > i32::MAX - 101, "the highest price");
    kani::cover!(!may_be && number > 0, "too much");
}
