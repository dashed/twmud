//! What Kani proves for every number: `conformance/prove.sh`.

use super::{after_some_time, after_upkeep, come_back, paid, taken};

/// Whatever somebody has and whatever something costs: nobody has more after they paid, and
/// they have paid all of it or are at the least that there is.
#[kani::proof]
fn nobody_gets_anything_by_paying() {
    let (had, cost) = (kani::any(), kani::any());
    kani::assume(cost >= 0);
    let left = paid(had, cost);
    assert!(left <= had);
    assert!(left == i16::MIN || i32::from(had) - i32::from(left) == cost);
    kani::cover!(left < 0 && had > 0, "they had less than it costs");
    kani::cover!(left == i16::MIN && had > left, "there is no less");
    kani::cover!(left == had, "it costs nothing, or they are at the least");
}

/// If something else spent the mana during a blow, upkeep still leaves at least zero.
#[kani::proof]
fn upkeep_stops_at_zero() {
    let (had, cost): (i16, u8) = (kani::any(), kani::any());
    let left = after_upkeep(had, cost);
    assert!(i32::from(left) == (i32::from(had) - i32::from(cost)).max(0));
    kani::cover!(had < 0 && left == 0);
    kani::cover!(had > 0 && had < i16::from(cost));
    kani::cover!(left > 0 && left < had);
}

/// Whatever is left to somebody and however strong a drain is, it leaves nobody more than they had, and
/// takes nobody below 0. It takes as much as it can.
#[kani::proof]
fn a_drain_takes_what_is_there() {
    let (had, strength): (i16, i32) = (kani::any(), kani::any());
    let taken = taken(had, strength);
    let left = paid(had, taken.into());
    assert!(i32::from(had) - i32::from(left) == i32::from(taken));
    assert!(if had < 0 { left == had } else { left >= 0 });
    assert!(taken == 0 || left == 0 || i32::from(taken) == strength);
    assert!(taken > 0 || had <= 0 || strength <= 0);
    kani::cover!(had < 0 && strength > 0, "there is less than nothing");
    kani::cover!(taken > 0 && left == 0, "there is less than it could take");
    kani::cover!(taken > 0 && left > 0, "something is left");
}

/// Whoever had more than they can have has not after an hour, and nobody else gets there. An hour
/// takes nothing from anybody else.
#[kani::proof]
fn an_hour_leaves_nobody_above_the_most() {
    let left: i16 = kani::any();
    let (gain, most) = (kani::any(), kani::any());
    let after = after_some_time(left, gain, most);
    kani::cover!(
        left > most && most < 0,
        "somebody is cut down to less than 0"
    );
    assert!(after <= most);
    assert!(after >= left || left > most);
    let all = i128::from(left) + i128::from(gain);
    assert!(after == most || i128::from(after) == all);
}

/// Whatever comes back in another way takes nothing from anybody, and nobody gets above the most by it.
#[kani::proof]
fn what_comes_back_takes_nothing() {
    let (left, gain, most): (i16, u32, i16) = (kani::any(), kani::any(), kani::any());
    let after = come_back(left, gain, most);
    assert!(after >= left);
    assert!(after == left || after <= most);
    assert!(left > most || after == after_some_time(left, gain.into(), most));
    kani::cover!(left > most, "they have more than they can have");
    kani::cover!(after > left && after < most, "they get all of it");
    kani::cover!(after == most && left < most, "they get up to the most");
}
