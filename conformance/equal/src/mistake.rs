//! What it teaches somebody that a skill has gone badly: `LearnFromMistake` in utility.c.
//!
//! Not here: what they read, and for which skills that is so. All who ask it say 90 percent, as
//! `Known::after_a_mistake` does.

use game::skills::{Known, Learning};

use crate::chance::Chance;

unsafe extern "C" {
    fn cpp_knows_after_a_mistake(known: i32, chance: &mut Chance<1>) -> i32;
}

fn teaches_as_much(rule: impl Fn(Known, &mut Chance<1>) -> Learning) {
    let known: Known = kani::any();
    let mut chance = Chance::up_to(101);
    let mut same_chance = chance;
    let there = unsafe { cpp_knows_after_a_mistake(known.0.into(), &mut same_chance) };
    let here = match rule(known, &mut chance) {
        Learning::Improved(now) => now,
        Learning::Nothing => known,
    };
    kani::cover!(there == 90 && known.0 == 89, "learned");
    kani::cover!(known.0 == 1 && there == 3, "better");
    kani::cover!(
        known.0 == 40 && there == 40 && chance.drawn(0) == 20 && chance.so_many() == 1,
        "no better"
    );
    kani::cover!(known.0 == 0 && chance.so_many() == 0, "knows nothing");
    kani::cover!(known.0 == 90 && chance.so_many() == 0, "nothing to learn");
    assert!(i32::from(here.0) == there);
    assert!(chance == same_chance);
}

#[kani::proof]
fn a_mistake_teaches_as_much() {
    teaches_as_much(|known, chance| known.after_a_mistake(chance));
}

#[kani::proof]
#[kani::should_panic]
fn more_than_mistakes_can_teach_here_is_noticed() {
    teaches_as_much(|known, chance| match known.after_a_mistake(chance) {
        Learning::Improved(_) => Learning::Improved(Known(known.0 + 2)),
        nothing => nothing,
    });
}
