//! One step of the bank with any number of outstanding wagers up to the number
//! of seats. The proof of chair ownership is in spec/blackjack.spock.
//! The C++ amounts and individual hands are checked in equal::blackjack.

use super::{End, Need, Outcome, Payment, SEATS, Wager, accepts};
use crate::world::live::money::{MOST, house_takes};

#[kani::proof]
fn every_wager_can_be_taken() {
    let (typed, hand, bank) = (kani::any(), kani::any::<u32>(), kani::any::<i32>());
    kani::assume(hand <= MOST);
    let result = accepts(typed, hand, bank);
    let right = typed.is_some_and(|coins| (100..=10_000).contains(&coins) && coins as u32 <= hand);
    assert!(result.is_ok() == (right && bank > 0));
    if let Ok(wager) = &result {
        assert!(Some(wager.amount() as i32) == typed);
    }
    kani::cover!(
        matches!(result, Err(Need::Poor)) && bank == 0,
        "the player is short first"
    );
    kani::cover!(
        matches!(result, Err(Need::Bank)) && typed == Some(99),
        "then the bank"
    );
    kani::cover!(result.is_ok() && bank == 1, "one coin opens the bank");
}

#[kani::proof]
fn every_credit_stops_at_the_ceiling() {
    let (has, coins) = (kani::any::<i32>(), kani::any::<u32>());
    let got = house_takes(has, coins);
    let after = i64::from(has) + i64::from(got);
    assert!(after == (i64::from(has) + i64::from(coins)).min(i64::from(MOST)));
    kani::cover!(has < 0 && after > 0, "debts are paid first");
    kani::cover!(got > 0 && got < coins, "a partial credit");
}

/// At zero or below there are no new wagers. The most that any hand can
/// pay is 25,000. Each payment removes one outstanding wager.
fn safe(bank: i32, open: usize) -> bool {
    open <= SEATS && bank >= -25_000 * (SEATS - open) as i32
}

#[kani::proof]
fn paying_every_hand_cannot_overdraw_an_integer() {
    let bank = kani::any::<i32>();
    let open = kani::any::<usize>();
    kani::assume(safe(bank, open));
    let coins = kani::any::<u32>();
    kani::assume((100..=10_000).contains(&coins));
    let wager = Wager::new(coins).unwrap();
    // A seat opens a wager, or the clock or a god changes the balance.
    if open < SEATS && accepts(Some(coins as i32), MOST, bank).is_ok() {
        assert!(safe(bank, open + 1));
    }
    assert!(safe(bank.max(0), open));
    let end = match kani::any::<u8>() {
        0 => End::Blackjack,
        1 => End::DealerBlackjack,
        2 => End::Stayed(Outcome::Win),
        3 => End::Stayed(Outcome::Loss),
        4 => End::Stayed(Outcome::Tie),
        5 => End::Stayed(Outcome::DealerBust),
        _ => End::Bust,
    };
    kani::assume(open > 0);
    // Standing up and sitting down again leave the bank alone just like a bust.
    let after = match wager.pays(end) {
        Payment::Player(prize) => bank - prize.amount() as i32,
        Payment::Dealer => bank + house_takes(bank, coins) as i32,
        Payment::Neither => bank,
    };
    assert!(safe(after, open - 1));
    kani::cover!(
        open == SEATS && bank == 1 && after == -24_999,
        "a win at a full table"
    );
    kani::cover!(open == 1 && after == -250_000, "the lower bound");
}
