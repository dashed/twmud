//! Steps of strength: `step_strength` in handler.c. And what it lets a monster wield:
//! `str_app` in constants.c.
//!
//! Both sides go step by step, so any number of steps is that many rounds of the same loop. The
//! proofs stop at 12, which goes over all steps of ten percent: with unknown numbers each round more
//! costs the solver more than the one before. That the rounds go on in the same way is not proved.
//! `keep_strength`, a loop around these loops, took the solver too long even for 12: the comparison
//! `effects::armed` has it.

use rules::abilities::heaviest_weapon;
use rules::effects::numbers::Strength;

unsafe extern "C" {
    fn cpp_strength(points: &mut i8, percent: &mut i16, steps: i32);
    fn cpp_heaviest_weapon(points: i8, percent: i16) -> i32;
}

const MOST: i32 = 12;

fn steps() -> i32 {
    let steps = kani::any();
    kani::assume(-MOST <= steps && steps <= MOST);
    steps
}

/// For every strength that the numbers can hold.
fn steps_are_the_same(by: impl Fn(Strength, i64) -> Strength) {
    let from = Strength {
        points: kani::any(),
        percent: kani::any(),
    };
    let steps = steps();
    let mut there = from;
    unsafe { cpp_strength(&mut there.points, &mut there.percent, steps) };
    assert!(by(from, steps.into()) == there);
    kani::cover!(there.points == 127 && steps == MOST, "stays the most");
    kani::cover!(there.points == -128 && steps == -MOST, "stays the least");
    kani::cover!(there.points == 18 && there.percent == 50, "in the percent");
    kani::cover!(from.points < 18 && there.points > 18, "over the percent");
}

#[kani::proof]
#[kani::unwind(14)]
fn up_to_12_steps_are_the_same() {
    steps_are_the_same(Strength::by);
}

#[kani::proof]
#[kani::unwind(14)]
#[kani::should_panic]
fn one_wrong_step_here_is_noticed() {
    steps_are_the_same(|from, steps| match from.points {
        101 => from,
        _ => from.by(steps),
    });
}

/// The heaviest weapon that a monster can wield, for every strength.
#[kani::proof]
fn the_heaviest_weapon_is_the_same() {
    let who = Strength {
        points: kani::any(),
        percent: kani::any(),
    };
    let there = unsafe { cpp_heaviest_weapon(who.points, who.percent) };
    assert!(heaviest_weapon(who) == there);
    kani::cover!(who.points == 18 && there == 23, "18 and 100 percent");
    kani::cover!(who.points < 0 && there == 1, "less than nothing");
}
