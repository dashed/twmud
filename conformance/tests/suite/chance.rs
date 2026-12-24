//! What chance alone explains of how often an outcome came up.

use ephyra::gens;

use crate::{cover, reaches};

/// In so many cases an outcome comes up at least once, if the inputs give it once in a hundred: they
/// leave it out in one run of 20,000. In 400 cases they do in one of 60, which failed on `main` on
/// 2026-12-24.
pub const ENOUGH: u64 = 1_000;

/// How often an outcome comes up at least, in so many cases, when the inputs give it once in a
/// hundred: four standard deviations below that, and never less than once. The seed is another one
/// each time, so a bar of 1% itself fails every other run of inputs that give 1%. For less than
/// [`ENOUGH`] cases this is once, which shows something only if it is reached.
pub fn fewest(cases: u64) -> u64 {
    let expected = cases as f64 * 0.01;
    let deviation = (expected * 0.99).sqrt();
    (expected - 4.0 * deviation).ceil().max(1.0) as u64
}

/// How likely it is that less than `bar` of `cases` have an outcome which each has with `chance`.
fn less_than(bar: u64, cases: u64, chance: f64) -> f64 {
    let (hit, miss) = (chance.ln(), (1.0 - chance).ln());
    let mut ways = 0.0;
    let mut sum = 0.0;
    for k in 0..bar {
        sum += f64::exp(ways + k as f64 * hit + (cases - k) as f64 * miss);
        ways += ((cases - k) as f64 / (k + 1) as f64).ln();
    }
    sum
}

/// Inputs that give an outcome often enough fail once in 10,000 runs at most, and those that give it
/// half as often fail nearly always.
#[test]
fn chance_alone_fails_no_test() {
    for cases in [
        ENOUGH, 1_200, 1_800, 2_000, 4_000, 10_000, 12_000, 30_000, 60_000,
    ] {
        let by_chance = less_than(fewest(cases), cases, 0.01);
        assert!(by_chance < 1e-4, "{cases}: {by_chance}");
    }
    for cases in [12_000, 30_000, 60_000] {
        let noticed = less_than(fewest(cases), cases, 0.005);
        assert!(noticed > 0.95, "{cases}: {noticed}");
    }
    for cases in [1, 30, 250, 1_000] {
        assert_eq!(fewest(cases), 1);
    }
    // What failed on `main` on 2026-12-24, with 114 of 12,000: every other run would.
    assert!(less_than(120, 12_000, 0.01) > 0.4);
}

/// One case in a hundred has it, so that most runs of 25 do not.
#[test]
fn a_rare_outcome_is_waited_for() {
    let mut cases = 0;
    reaches(&["rare"], 25, gens::int(0..=99), |number: i32| {
        cases += 1;
        cover(number == 42, "rare");
    });
    assert!(cases >= 25);
}

#[test]
#[should_panic(expected = "never: 0 of 1000 cases")]
fn an_outcome_that_never_comes_up_is_missed() {
    let outcomes = ["always", "never"];
    reaches(&outcomes, 25, gens::int(0..=99), |number: i32| {
        cover(true, "always");
        cover(number > 99, "never");
    });
}
