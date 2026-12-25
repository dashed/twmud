//! How well somebody can do something: the class `skill_percent` in structs.h, with `learns` and
//! `change_skill` in handler.c.
//!
//! In the server the sum of all changes is kept, and in Rust the changes are. This says for any two of
//! them that the sum is the same. The first can stand for all that came before, as what it adds is any
//! number, so it holds for as many as there are: that Rust adds them one by one is read.

use rules::effects::change::Change;
use rules::effects::numbers::skill;

unsafe extern "C" {
    fn cpp_skill(skill: i32, learned: i32, on: &[i8; 2], by: &[i64; 2]) -> i32;
}

/// `MAX_SKILLS` in structs.h.
const SKILLS: usize = 490;
/// The sum in the server is a `long`, and nothing says what it is beyond its ends. No item and no
/// effect gives as much as that.
const FURTHEST: i64 = i64::MAX / 4;

fn is_the_same(rule: impl Fn(usize, u8, &[Change]) -> u8) {
    let (which, learned): (usize, u8) = (kani::any(), kani::any());
    kani::assume(which < SKILLS);
    let (on, by): ([i8; 2], [i64; 2]) = (kani::any(), kani::any());
    for by in by {
        kani::assume(-FURTHEST <= by && by <= FURTHEST);
    }
    let there = unsafe { cpp_skill(which as i32, learned.into(), &on, &by) };
    let changes = [0, 1].map(|at| Change {
        on: on[at],
        by: by[at],
        flags: 0,
    });
    let here = rule(which, learned, &changes);
    assert!(i32::from(here) == there);
    kani::cover!(learned > 0 && there == 0, "a change takes it all");
    kani::cover!(learned < 255 && there == 255, "as good as one can be");
    kani::cover!(there != 0 && there < learned.into(), "less than learned");
}

#[kani::proof]
#[kani::unwind(36)]
fn any_2_changes_add_up_the_same() {
    is_the_same(skill);
}

#[kani::proof]
#[kani::unwind(36)]
#[kani::should_panic]
fn one_wrong_skill_here_is_noticed() {
    // 155 is to ride.
    is_the_same(|which, learned, changes| match which {
        155 => learned,
        _ => skill(which, learned, changes),
    });
}
