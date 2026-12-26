//! Kani checks the same charge that the world takes after an aura acts.

use super::Unpaid;

/// Every three consecutive beats cost exactly one upkeep, whatever the price or starting point.
#[kani::proof]
fn each_third_beat_costs_one_upkeep() {
    let start: Unpaid = kani::any();
    let cost: u8 = kani::any();
    let mut unpaid = start;
    let first = unpaid.charge(cost);
    let second = unpaid.charge(cost);
    let third = unpaid.charge(cost);
    assert!(start == unpaid);
    assert!(u16::from(first) + u16::from(second) + u16::from(third) == u16::from(cost));
    assert!(start != Unpaid::None || [first, second, third] == [0, 0, cost]);
    kani::cover!(first != 0);
    kani::cover!(second != 0);
    kani::cover!(third != 0);
}
