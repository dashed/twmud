//! What each line of the table means, for any two gods.

use super::Whom;
use crate::player::MOST_TRUST;

fn trust() -> i32 {
    let trust: i8 = kani::any();
    trust.into()
}

/// Nobody does it to themselves, nor two to each other.
#[kani::proof]
fn lower_is_never_oneself_nor_each_other() {
    let (own, theirs) = (trust(), trust());
    kani::cover!(Whom::Lower.may(own, theirs));
    if Whom::Lower.may(own, theirs) {
        assert!(own != theirs);
        assert!(!Whom::Lower.may(theirs, own));
    }
}

/// Whom only those below may be touched by is touched by nobody above, but for gods of the highest
/// trust, and nobody has more than these.
#[kani::proof]
fn nobody_touches_whoever_is_above() {
    let whom: Whom = kani::any();
    let (own, theirs) = (trust(), trust());
    kani::assume(own <= MOST_TRUST.into() && theirs <= MOST_TRUST.into());
    kani::cover!(whom.may(own, theirs) && whom == Whom::LowerOrHighest && own == theirs);
    if whom.may(own, theirs) && whom != Whom::Everybody {
        assert!(theirs <= own);
        if whom == Whom::LowerOrHighest && theirs == own {
            assert!(own == MOST_TRUST.into());
        }
    }
}

/// Whoever is trusted more may do no less.
#[kani::proof]
fn more_trust_is_no_less_right() {
    let whom: Whom = kani::any();
    let (own, more, theirs) = (trust(), trust(), trust());
    kani::assume(own <= more && more <= MOST_TRUST.into());
    kani::cover!(own < more && whom.may(own, theirs));
    if whom.may(own, theirs) {
        assert!(whom.may(more, theirs));
    }
}
