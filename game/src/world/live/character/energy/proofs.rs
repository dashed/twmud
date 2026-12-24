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

/// Whoever had more than they can have has not after an hour, and nobody else gets there. That is
/// so for a gain that takes nothing, which `recovery::amounts` proves for whoever can have 0 or
/// more.
#[kani::proof]
fn an_hour_leaves_nobody_above_the_most() {
    let left: i16 = kani::any();
    let gain = kani::any_where(|gain: &i32| *gain >= 0);
    let most = kani::any_where(|most: &i32| *most >= 0);
    let after = i32::from(come_back(left, gain, most));
    kani::cover!(
        i32::from(left) > most && after == most,
        "somebody is cut down"
    );
    assert!(after <= most);
    // What comes back takes nothing from whoever has less than they can have.
    let before = i32::from(left);
    if before <= most && most <= i16::MAX.into() {
        assert!(before <= after);
    }
}
