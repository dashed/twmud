//! What Kani proves for every number: `conformance/prove.sh`.

use super::{come_back, paid};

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

/// Whoever had more than they can have has not after an hour, and nobody else gets there. An hour
/// takes nothing from anybody else.
#[kani::proof]
fn an_hour_leaves_nobody_above_the_most() {
    let left: i16 = kani::any();
    let (gain, most) = (kani::any(), kani::any());
    let after = come_back(left, gain, most);
    kani::cover!(
        left > most && most < 0,
        "somebody is cut down to less than 0"
    );
    assert!(after <= most);
    assert!(after >= left || left > most);
    let all = i64::from(left) + i64::from(gain);
    assert!(after == most || i64::from(after) == all);
}
