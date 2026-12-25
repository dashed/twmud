use super::{Merit, best};
use crate::random::Random;

/// It draws anything that it may.
struct Any;

impl Random for Any {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        assert!(from <= to);
        let drawn = kani::any();
        kani::assume((from..=to).contains(&drawn));
        drawn
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("nothing here draws from the other generator")
    }
}

/// As many as the longest set of the server has: `MAX_SET_SIZE`.
const MOST: usize = 11;

/// One that is there is picked, and none is better.
#[kani::proof]
#[kani::unwind(13)]
fn nothing_better_is_left() {
    let all: [Merit; MOST] = kani::any();
    let count: usize = kani::any_where(|count| *count <= MOST);
    let merits = &all[..count];
    let picked = best(merits, &mut Any);
    assert_eq!(picked.is_none(), merits.is_empty());
    if let Some(picked) = picked {
        let other: usize = kani::any_where(|other| *other < count);
        assert!(merits[other] <= merits[picked]);
    }
    kani::cover!(picked == Some(MOST - 1));
}

/// Luck can pick each of the best.
#[kani::proof]
#[kani::unwind(13)]
fn each_of_the_best_has_a_chance() {
    let merits = [Merit::new(3, 7), Merit::new(1, 9), Merit::new(3, 7)].map(Option::unwrap);
    let picked = best(&merits, &mut Any);
    kani::cover!(picked == Some(0));
    kani::cover!(picked == Some(2));
    assert!(picked != Some(1));
}

/// What is of no use has no merit, and so nobody can pick it.
#[kani::proof]
fn only_what_is_of_use_has_merit() {
    let (worth, level) = (kani::any(), kani::any());
    let merit = Merit::new(worth, level);
    assert_eq!(merit.is_some(), worth > 0);
    kani::cover!(merit.is_some());
    kani::cover!(merit.is_none());
}
