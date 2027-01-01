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

/// Starting or joining an effect through `EffectsMut::begin` / `join` can never grant `CHARM` or
/// `GROUP` directly (whether via `Change.flags` or `On::Affected`), while preserving every other
/// flag including `MoreAffectFlags` under `On::FlagsOfMore` (B11).
#[kani::proof]
fn an_effect_cannot_charm_or_group_by_itself() {
    let effect = Effect {
        of: kani::any(),
        left: kani::any(),
        change: Change {
            on: kani::any(),
            by: kani::any(),
            flags: kani::any(),
        },
        lasts: crate::effects::lasting::Lasts::Hours,
        bonus: kani::any(),
        caster: None,
    };
    let before = effect.change.flags();
    let clean = unbound_effect(effect);
    let after = clean.change.flags();
    let (Unbound(expected), bonds) = Unbound::split(before);
    assert!(!after.affected.has(AffectFlags::CHARM));
    assert!(!after.affected.has(AffectFlags::GROUP));
    assert_eq!(after, expected);
    kani::cover!(bonds == AffectFlags::CHARM.with(AffectFlags::GROUP));
    kani::cover!(before.more != MoreAffectFlags::default() && after == before);
}

/// Negative control: omitting bond stripping lets an effect smuggle `CHARM` past `World::charm`.
#[kani::proof]
#[kani::should_panic]
fn forgetting_to_strip_bonds_is_noticed() {
    let raw_flags: i64 = kani::any();
    let after = AffectFlags(raw_flags.cast_unsigned());
    kani::cover!(after.has(AffectFlags::CHARM));
    assert!(!after.has(AffectFlags::CHARM));
}
