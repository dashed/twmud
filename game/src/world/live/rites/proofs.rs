//! What an aura costs and who belongs to a probe.

use rules::handles::Handles;

use super::{CharacterId, Does, Id, Rite, Unpaid};

/// Every three consecutive beats cost exactly one upkeep, whatever the price or starting point.
#[kani::proof]
fn each_third_beat_costs_one_upkeep() {
    let start: Unpaid = kani::any();
    let cost: u8 = kani::any();
    let mut unpaid = start;
    let first = unpaid.charge(cost);
    let second = unpaid.charge(cost);
    let third = unpaid.charge(cost);
    assert!(start == unpaid);
    assert!(u16::from(first) + u16::from(second) + u16::from(third) == u16::from(cost));
    assert!(start != Unpaid::None || [first, second, third] == [0, 0, cost]);
    kani::cover!(first != 0);
    kani::cover!(second != 0);
    kani::cover!(third != 0);
}

/// Only the caster starts the wait. Either participant leaving ends it.
/// A spell that merely waits for more casters belongs to its caster alone.
#[kani::proof]
#[kani::unwind(6)]
fn a_probe_depends_on_both_people() {
    let mut ids = Handles::new();
    let mut new = || -> CharacterId { Id::new(ids.insert(()).unwrap()) };
    let (of, whom, third) = (new(), new(), new());
    let room = Id::new(Handles::new().insert(()).unwrap());
    let probe = Rite {
        of,
        does: Does::Probes { room, whom },
    };
    let spell = Rite {
        of,
        does: Does::Waits {
            room,
            spell: super::Skill::Enforest,
            place: 0,
        },
    };
    let who = if kani::any() {
        of
    } else if kani::any() {
        whom
    } else {
        third
    };
    assert!(probe.probe_by(who) == (who == of).then_some(whom));
    assert!(probe.depends_on(who) == (who != third));
    assert!(spell.probe_by(who).is_none());
    assert!(spell.depends_on(who) == (who == of));
    kani::cover!(probe.probe_by(who).is_some());
    kani::cover!(probe.probe_by(who).is_none() && probe.depends_on(who));
    kani::cover!(!probe.depends_on(who));
}
