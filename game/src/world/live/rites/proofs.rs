//! What an aura costs, who belongs to a probe and how a pulse advances.

use rules::handles::Handles;

use super::{CharacterId, Does, Id, Rite, Unpaid, Wave};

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

/// A complete pulse lasts ten seconds if the clock keeps up. Only two
/// accuracy rolls are made per victim. A shockwave hits whoever is eligible.
#[kani::proof]
#[kani::unwind(6)]
fn a_pulse_has_three_waves() {
    let first = Wave::First;
    let second = first.next().unwrap();
    let last = second.next().unwrap();
    assert!(first.delay().get() == 3);
    assert!(second.delay().get() == 2);
    assert!(last.delay().get() == 5 && last.next().is_none());

    let known: u8 = kani::any();
    let roll: u8 = kani::any();
    kani::assume((1..=101).contains(&roll));
    let mut draws = 0u8;
    let mut draw = || {
        draws += 1;
        i32::from(roll)
    };
    assert!(first.sides(known, &mut draw) == (roll <= known).then_some(10));
    assert!(second.sides(known, &mut draw) == Some(5));
    assert!(last.sides(known, &mut draw) == (roll <= known).then_some(20));
    assert!(draws == 2);
    kani::cover!(known == roll);
    kani::cover!(known == 100 && roll == 101);

    // A pulse is tied to just one body and the first room, even if a new room
    // has been built under the same number in the meantime.
    let mut rooms = Handles::new();
    let old = rooms.insert(42).unwrap();
    let room = Id::new(old);
    assert!(rooms.remove(old) == Some(42));
    let rebuilt = Id::new(rooms.insert(42).unwrap());
    assert!(room != rebuilt);
    let mut people = Handles::new();
    let of = Id::new(people.insert(()).unwrap());
    let other = Id::new(people.insert(()).unwrap());
    let wave = if kani::any() {
        first
    } else if kani::any() {
        second
    } else {
        last
    };
    let pulse = Rite {
        of,
        does: Does::Pulses { room, wave },
    };
    assert!(pulse.depends_on(of) && !pulse.depends_on(other));
    assert!(pulse.pulses_in(room) && !pulse.pulses_in(rebuilt));
}

/// A trap belongs only to its setter. A change of room, and a probe or trap of
/// somebody else, cannot make its timer theirs.
#[kani::proof]
#[kani::unwind(6)]
fn a_trap_goes_with_its_setter() {
    use super::Trap;
    let mut ids = Handles::new();
    let mut fresh = || -> CharacterId { Id::new(ids.insert(()).unwrap()) };
    let (of, other) = (fresh(), fresh());
    let who = if kani::any() { of } else { other };
    let (trap, seconds) = if kani::any() {
        (Trap::Fire, 12)
    } else if kani::any() {
        (Trap::Sleep, 10)
    } else {
        (Trap::Poison, 8)
    };
    let rite = Rite {
        of,
        does: Does::Trap(trap),
    };
    assert!(rite.depends_on(who) == (of == who));
    assert!(rite.probe_by(who).is_none());
    assert!(trap.seconds().get() == seconds);
    kani::cover!(trap == Trap::Fire && rite.depends_on(who));
    kani::cover!(trap == Trap::Sleep && !rite.depends_on(who));
    kani::cover!(trap == Trap::Poison && rite.depends_on(who));
}
