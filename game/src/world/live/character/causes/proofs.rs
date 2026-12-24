//! For any flags at all.

use super::*;
use crate::world::flags::{Immunities, MoreAffectFlags};
use crate::world::template::Immunity;

/// No flag is lost, and what anything can set never says that somebody follows.
#[kani::proof]
fn each_flag_is_on_one_side() {
    let flags = Flags {
        affected: AffectFlags(kani::any()),
        more: MoreAffectFlags(kani::any()),
        immunity: Immunity {
            resistant: Immunities(kani::any()),
            immune: Immunities(kani::any()),
            susceptible: Immunities(kani::any()),
        },
    };
    let (Unbound(free), bonds) = Unbound::split(flags);
    let both = AffectFlags::CHARM.with(AffectFlags::GROUP);
    assert!(free.with(Flags::affected(bonds)) == flags);
    assert!(!free.affected.has(both));
    assert!(bonds.without(both) == AffectFlags::default());
    kani::cover!(bonds == both, "both");
}
