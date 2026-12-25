//! What somebody keeps of what they learn, and what is left when they forget: `gain_exp` and
//! `gain_exp_heal` in utility.c.
//!
//! Not here:
//! - What they read of it: `experience` compares some cases.
//! - A loss of 2,147,483,648, the lowest `int`. The rule is given how much it is, and that has no `int`.

use rules::experience::{Learned, Learner, learned, learned_by_healing, lost};

/// What the server counts of their classes: `HowManyClasses`, `GetMinLevel` and `GetMaxLevel`.
#[repr(C)]
#[derive(Clone, Copy)]
struct There {
    classes: i32,
    lowest: i32,
    highest: i32,
}

unsafe extern "C" {
    fn cpp_gains(before: i64, who: &There, gain: i32, by_healing: bool) -> i64;
}

/// Somebody with up to three classes. Whoever has more learns as one with three does.
fn anybody() -> (There, Learner) {
    let mut there = There {
        classes: 0,
        lowest: 0,
        highest: 0,
    };
    let mut here = Learner::NONE;
    let levels: [u8; 3] = kani::any();
    for level in levels {
        here = here.with(level);
        if level > 0 {
            let level = level.into();
            there.lowest = if there.classes == 0 {
                level
            } else {
                there.lowest.min(level)
            };
            there.highest = there.highest.max(level);
            there.classes += 1;
        }
    }
    (there, here)
}

/// Nobody has less than nothing, and what is far beyond the last level does not come up.
fn any_experience() -> i64 {
    let before = kani::any();
    kani::assume(0 <= before && before <= 1 << 40);
    before
}

fn all_learn_the_same(by_healing: bool, learned: impl Fn(i64, Learner, i32) -> Learned) {
    let (there, here) = anybody();
    let (before, by) = (any_experience(), kani::any());
    // A beginner gets twice as much, which has to fit into an `int`.
    kani::assume(0 <= by && by <= i32::MAX / 2);
    let theirs = unsafe { cpp_gains(before, &there, by, by_healing) };
    let ours = learned(before, here, by);
    assert!(ours.experience == theirs);
    kani::cover!(ours.full && there.classes == 1, "full");
    kani::cover!(!ours.full && ours.wasted > 0, "too much at once");
    kani::cover!(
        !ours.full && there.classes == 2 && ours.gained > 1_000,
        "two classes"
    );
    kani::cover!(
        !ours.full && there.classes == 3 && ours.gained > 1_000,
        "three"
    );
}

#[kani::proof]
#[kani::unwind(12)]
fn everybody_learns_the_same() {
    all_learn_the_same(false, learned);
}

#[kani::proof]
#[kani::unwind(12)]
fn healers_learn_the_same() {
    all_learn_the_same(true, learned_by_healing);
}

/// One point more, for one gain.
fn wrongly(
    learned: impl Fn(i64, Learner, i32) -> Learned,
) -> impl Fn(i64, Learner, i32) -> Learned {
    move |before, who, by| {
        let mut ours = learned(before, who, by);
        ours.experience += i64::from(by == 1_003);
        ours
    }
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::should_panic]
fn one_point_too_many_here_is_noticed() {
    all_learn_the_same(false, wrongly(learned));
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::should_panic]
fn a_healers_point_too_many_here_is_noticed() {
    all_learn_the_same(true, wrongly(learned_by_healing));
}

fn all_forget_the_same(lost: impl Fn(i64, i32) -> i64) {
    let (there, _) = anybody();
    let (before, by): (_, i32) = (any_experience(), kani::any());
    kani::assume(by < 0 && by > i32::MIN);
    let theirs = unsafe { cpp_gains(before, &there, by, kani::any()) };
    assert!(lost(before, -by) == theirs);
    kani::cover!(theirs == 0 && before > 0, "all");
    kani::cover!(theirs > 0, "some");
}

#[kani::proof]
#[kani::unwind(12)]
fn everybody_forgets_the_same() {
    all_forget_the_same(lost);
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::should_panic]
fn a_point_kept_here_is_noticed() {
    all_forget_the_same(|before, by| lost(before, by - i32::from(by == 1_003)));
}
