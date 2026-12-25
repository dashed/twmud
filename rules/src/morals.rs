//! Good and evil, and what a kill does to whoever has killed: `change_alignment` and `lean` in
//! `src/fight.c`.

/// So far from 0 somebody is good, and as far below it they are evil: `IS_GOOD` and `IS_EVIL`.
pub const FAR: i32 = 350;

/// Nobody gets further from 0 by what they do.
pub const MOST: i32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Good,
    Evil,
    Neither,
}

impl Side {
    #[must_use]
    pub fn of(stands: i32) -> Side {
        if stands >= FAR {
            Side::Good
        } else if stands <= -FAR {
            Side::Evil
        } else {
            Side::Neither
        }
    }
}

/// Where somebody stands who has killed another one: a step away from where that one stood. The step
/// is the longest for whoever kills their own kind, and the shortest for good that kills evil, or the
/// other way round. A paladin gets three times as much for killing somebody below 0.
#[must_use]
pub fn after_a_kill(own: i32, dead: i32, is_paladin: bool) -> i32 {
    let parts = match (Side::of(own), Side::of(dead)) {
        (Side::Good, Side::Evil) | (Side::Evil, Side::Good) => 1000,
        (Side::Good, Side::Good) | (Side::Evil, Side::Evil) => 250,
        _ => 500,
    };
    let part = dead / parts;
    let step = if is_paladin && part < 0 {
        part * 3
    } else {
        part
    };
    let stands = i64::from(own) - i64::from(step);
    if stands > MOST as i64 {
        MOST
    } else if stands < -MOST as i64 {
        -MOST
    } else {
        stands as i32
    }
}

/// For everybody, wherever they and whomever they kill may stand.
#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn a_kill_leads_away_from_the_dead() {
        let (own, dead): (i32, i32) = (kani::any(), kani::any());
        kani::assume(-MOST <= own && own <= MOST);
        let after = after_a_kill(own, dead, kani::any());
        assert!(-MOST <= after && after <= MOST);
        assert!(dead < 0 || after <= own);
        assert!(dead > 0 || after >= own);
        kani::cover!(after < own);
        kani::cover!(after > own);
        kani::cover!(after == own && dead > 0, "they stood too near");
    }

    #[kani::proof]
    fn whoever_kills_evil_stays_good() {
        let (own, dead): (i32, i32) = (kani::any(), kani::any());
        kani::assume(-MOST <= own && own <= MOST);
        kani::assume(Side::of(own) == Side::Good && Side::of(dead) == Side::Evil);
        let after = after_a_kill(own, dead, kani::any());
        assert!(Side::of(after) == Side::Good);
        kani::cover!(after == MOST);
    }
}
