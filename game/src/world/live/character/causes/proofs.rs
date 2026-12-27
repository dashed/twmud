//! For any flags, and for any limit on hit points.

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

/// Equipment and spells still count when the evil eye lowers the limit.
/// Their total change comes off once when they end.
#[kani::proof]
// Comparing the five saving throws reads ten bytes.
#[kani::unwind(12)]
fn the_eye_leaves_room_for_one_hit_point() {
    let own = Numbers {
        most_hit_points: kani::any(),
        ..Numbers::default()
    };
    let bonus = kani::any::<i32>();
    let changes = [Change {
        on: 13,
        by: i64::from(bonus),
        flags: 0,
    }];
    let seen = own.changed(&changes);
    let after = own.seen_as(seen, after_eye(seen), &changes);
    let before = seen.most_hit_points;
    let limit = if before > 10 { before - 10 } else { 1 };
    kani::cover!(before == 11, "the last ten");
    kani::cover!(before == 1, "one stays one");
    kani::cover!(before < 0, "a limit below zero");
    kani::cover!(before > 11 && bonus < 0, "a smaller limit while worn");
    kani::cover!(
        before < 11 && bonus > 10,
        "more from equipment than is left"
    );
    assert_eq!(
        after.changed(&changes),
        Numbers {
            most_hit_points: limit,
            ..seen
        }
    );
    assert_eq!(after.most_hit_points, limit.wrapping_sub(bonus));
}
