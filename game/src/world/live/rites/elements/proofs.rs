//! The same fixed storage and clock as the live spell, for any reachable prefix.

use super::{Absorbing, Charge, MOST_CHARGES, PULSES_IN_AN_HOUR, Skill, Tick};

#[kani::proof]
fn only_active_pulses_cost_mana() {
    let mut charges = Absorbing::NEW;
    let before: u16 = kani::any();
    kani::assume(before < 300);
    charges.unpaid = before;
    charges.on = kani::any();
    let tick = charges.next();
    assert!(PULSES_IN_AN_HOUR == 300);
    if !charges.on {
        assert!(matches!(tick, Tick::Off) && charges.unpaid == before);
        kani::cover!(before == 299);
    } else if before == 299 {
        assert!(matches!(tick, Tick::PayFirst) && charges.unpaid == 0);
        kani::cover!(before == 299);
    } else {
        assert!(matches!(tick, Tick::Gather) && charges.unpaid == before + 1);
    }
}

/// Any spell at any position can be distinguished from its neighbours by
/// whether it was direct. A newly taken spell has a different name as well.
#[kani::proof]
#[kani::unwind(12)]
fn at_most_ten_charges_oldest_first() {
    let level: u8 = kani::any();
    let god: bool = kani::any();
    let limit = Absorbing::limit(level, god);
    let allowed = (10 * u16::from(level) / 125).min(10);
    assert!(limit == if god { 10 } else { usize::from(allowed) });
    assert!(MOST_CHARGES == 10);

    let held: usize = kani::any();
    kani::assume(held <= MOST_CHARGES);
    let direct: [bool; MOST_CHARGES] = kani::any();
    let mut queue = Absorbing::NEW;
    let mut i = 0;
    while i < held {
        queue.held[i] = Some(Charge {
            spell: Skill::AcidBlast,
            sides: 16,
            direct: direct[i],
        });
        i += 1;
    }
    let old = queue.held;
    let new = Charge {
        spell: Skill::Fireball,
        sides: 19,
        direct: kani::any(),
    };
    let kept = queue.keep(new, limit);
    assert!(kept == (held < limit));
    let n: usize = kani::any();
    kani::assume(n < MOST_CHARGES);
    let expected = |i: usize| {
        if i >= MOST_CHARGES {
            None
        } else if kept && i == held {
            Some(new)
        } else {
            old[i]
        }
    };
    assert!(queue.held[n] == expected(n));
    assert!(queue.spend() == expected(0));
    assert!(queue.held[n] == expected(n + 1));

    kani::cover!(held == 9 && kept);
    kani::cover!(!god && level >= 138 && held == 10 && !kept);
    kani::cover!(held == 0 && !kept);
    kani::cover!(held > limit && !kept);
}
