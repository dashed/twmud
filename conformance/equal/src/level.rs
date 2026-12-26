//! Who gains a level with a guild master, and what it costs: `GainLevel` in spec_mobs.c.
//!
//! Not here: what comes with a level (`advance_level`), and what they read. Stories compare both.

use rules::experience::CLASSES;
use rules::progress::{CannotRise, Progress};

unsafe extern "C" {
    fn cpp_gains_a_level(experience: &mut i64, levels: &mut [u8; CLASSES], class: i32) -> bool;
}

fn all_rise_the_same(earns: impl FnOnce(&mut Progress, usize) -> Result<u8, CannotRise>) {
    let (mut experience, mut levels) = (kani::any(), kani::any());
    let class = kani::any();
    kani::assume(class < CLASSES);
    let mut ours = Progress::new(experience, levels);
    let theirs = unsafe { cpp_gains_a_level(&mut experience, &mut levels, class as i32) };
    kani::cover!(theirs && experience == 0, "just enough");
    kani::cover!(!theirs && levels[class] < 125, "too little");
    kani::cover!(!theirs && experience > 1 << 32, "the highest level");
    let earned = earns(&mut ours, class);
    assert!(earned.is_ok() == theirs);
    assert!(ours == Progress::new(experience, levels));
}

#[kani::proof]
#[kani::unwind(12)]
fn everybody_rises_the_same() {
    all_rise_the_same(Progress::earns_a_level);
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::should_panic]
fn a_level_for_less_here_is_noticed() {
    all_rise_the_same(|who, class| {
        let earned = who.earns_a_level(class);
        if earned == Ok(42) {
            who.learns(1);
        }
        earned
    });
}
