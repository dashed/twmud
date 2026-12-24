//! What Kani proves for every value: `conformance/prove.sh`.

use super::{Saver, Saving, throw};
use crate::class::{Class, Levels};
use crate::random::Random;

/// This number, whatever is asked for.
struct Drawn(i32);

impl Random for Drawn {
    fn number(&mut self, _: i32, _: i32) -> i32 {
        self.0
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        self.0
    }
}

/// Whatever is on somebody, and with a bonus of up to 1,000 either way: a 1 saves nobody, a god needs
/// no luck, and a larger number or more help never makes it worse.
#[kani::proof]
#[kani::unwind(12)]
fn a_one_saves_nobody() {
    let levels = Levels(kani::any());
    let throws = kani::any();
    let is_immortal = kani::any();
    let saving: Saving = kani::any();
    let bonus: i32 = kani::any_where(|bonus| (-1000..=1000).contains(bonus));
    let more: i32 = kani::any_where(|more| (0..=1000).contains(more));
    let drawn: i32 = kani::any_where(|drawn| (1..=20).contains(drawn));
    let saver = Saver {
        levels: &levels,
        throws: &throws,
        is_immortal,
    };
    let saves = |bonus, drawn| saver.saves(saving, bonus, &mut Drawn(drawn));
    let is_saved = saves(bonus, drawn);
    assert!(!is_immortal || is_saved);
    assert!(is_immortal || drawn > 1 || !is_saved);
    assert!(!is_saved || saves(bonus + more, drawn));
    assert!(!is_saved || drawn == 20 || saves(bonus, drawn + 1));
    kani::cover!(!is_immortal && is_saved && drawn == 2);
    kani::cover!(!is_saved && drawn == 20);
}

/// No level makes a throw worse than a lower one, but for the last of the psionicists against rods,
/// which is better than all.
#[kani::proof]
fn levels_help() {
    let class: Class = kani::any();
    let saving: Saving = kani::any();
    let level: u8 = kani::any_where(|level| *level < 255);
    let (now, next) = (throw(class, level, saving), throw(class, level + 1, saving));
    assert!(next <= now && (0..=18).contains(&next));
    kani::cover!(next < now);
    kani::cover!(next == 0);
}
