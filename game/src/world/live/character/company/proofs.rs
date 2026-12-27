//! Befriending, hypnosis and the spells that charm use the same flags.

use super::{Charm, Effect, MonsterFlags};
use crate::effects::change::Change;
use crate::effects::lasting::{Form, Lasts};

/// Taming changes just the three bits of fix_mob_bits, preserving even unknown old flags.
#[kani::proof]
fn taming_spares_all_other_flags() {
    let before = MonsterFlags(kani::any());
    let player = kani::any();
    let permanent = kani::any();
    let charm = if permanent {
        Charm::ForGood
    } else {
        Charm::While(Effect {
            of: 130,
            left: 2,
            change: Change {
                on: 0,
                by: 0,
                flags: 0,
            },
            lasts: Lasts::Mana {
                cost: 1,
                form: Form::Unchanged,
            },
            bonus: 0,
            caster: None,
        })
    };
    let after = charm.tamed(before, player);
    let wild = MonsterFlags::AGGRESSIVE.with(MonsterFlags::META_AGG);
    let changed = wild.with(MonsterFlags::SENTINEL);
    assert!(after.without(changed) == before.without(changed));
    if permanent || !player {
        assert!(!after.has(MonsterFlags::AGGRESSIVE));
        assert!(!after.has(MonsterFlags::META_AGG));
        assert!(after.has(MonsterFlags::SENTINEL));
    } else {
        assert!(after == before);
    }
    kani::cover!(player && permanent && before != after);
    kani::cover!(player && !permanent && after.has(MonsterFlags::AGGRESSIVE));
}
