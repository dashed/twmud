//! What a guild master teaches whom: `PracSpell` in spec_mobs.c.
//!
//! Not here: how the skill is found by its name, and what they read. Stories compare both.

use game::skills::{Asked, Known, lesson};

#[repr(C)]
struct There {
    least: u8,
    is_skill: bool,
    for_pure: bool,
    master: i32,
    level: u8,
    is_pure: bool,
    sessions: i8,
    known: i32,
    intelligence: i8,
}

unsafe extern "C" {
    /// Whether there was a lesson, and how many they can still have and how well they know it then.
    fn cpp_teaches(asked: &There, sessions: &mut i8, known: &mut i32) -> bool;
}

fn everybody_learns(lesson: impl FnOnce(&Asked) -> Option<u8>) {
    let is_skill = kani::any();
    let asked = Asked {
        least: kani::any(),
        for_pure: kani::any(),
        most: if is_skill { 90 } else { 95 },
        master: kani::any(),
        level: kani::any(),
        is_pure: kani::any(),
        practices: kani::any(),
        known: Known(kani::any()),
        intelligence: kani::any(),
    };
    // `GET_INT` gives no less than 1 and no more than 25, and so does `CutAbilities`:
    // `rules::abilities::proofs::each_has_its_row`.
    kani::assume(1 <= asked.intelligence && asked.intelligence <= 25);
    let there = There {
        least: asked.least,
        is_skill,
        for_pure: asked.for_pure,
        master: asked.master.into(),
        level: asked.level,
        is_pure: asked.is_pure,
        sessions: asked.practices,
        known: asked.known.0.into(),
        intelligence: asked.intelligence as i8,
    };
    let (mut sessions, mut known) = (0, 0);
    let theirs = unsafe { cpp_teaches(&there, &mut sessions, &mut known) };
    kani::cover!(theirs && known == 95, "the best");
    kani::cover!(theirs && known < 90, "better");
    kani::cover!(!theirs && asked.practices > 0, "no lesson");
    match lesson(&asked) {
        Some(ours) => {
            assert!(theirs && i32::from(ours) == known);
            assert!(sessions == asked.practices - 1);
        }
        None => assert!(!theirs && sessions == asked.practices && known == asked.known.0.into()),
    }
}

#[kani::proof]
fn everybody_is_taught_the_same() {
    everybody_learns(|asked| lesson(asked).ok().map(|lesson| lesson.known().0));
}

#[kani::proof]
#[kani::should_panic]
fn a_lesson_too_good_here_is_noticed() {
    everybody_learns(|asked| {
        let known = lesson(asked).ok()?.known().0;
        Some(known + u8::from(known == 77))
    });
}
