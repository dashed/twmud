//! What Kani proves for every number: `conformance/prove.sh`.

use super::paid;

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
