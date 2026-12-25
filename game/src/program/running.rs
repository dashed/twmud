//! How much programs can do before they end.

use std::cell::Cell;

use super::{MOST_LEVELS, MOST_PROGRAMS, MOST_STEPS};

/// How many programs run inside each other, how many of their parts do, and how much they have done
/// since the first of them began.
///
/// There is one for all programs of the game, in [`super::Programs`], and it never leaves this
/// part. So whatever a program starts, by whatever way, counts for the same limit, and nothing
/// that the rest of the game does can begin a new count.
#[derive(Debug, Default)]
pub(super) struct Running {
    depth: Cell<u32>,
    levels: Cell<u32>,
    steps: Cell<u32>,
}

/// One program that runs, or one function that it calls. It is through when this is dropped.
#[must_use]
pub(super) struct Turn<'a>(&'a Running);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.depth.set(self.0.depth.get() - 1);
    }
}

/// A part of a program or a command that is carried out inside another one. It is through when this
/// is dropped.
#[must_use]
pub struct Level<'a>(Option<&'a Running>);

impl Drop for Level<'_> {
    fn drop(&mut self) {
        if let Some(running) = self.0 {
            running.levels.set(running.levels.get() - 1);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Steps {
    More,
    /// This was the last one, and nothing is done with it.
    Last,
    None,
}

impl Running {
    /// One program more, if so many can run.
    pub fn starts(&self) -> Option<Turn<'_>> {
        let depth = self.depth.get();
        if depth >= MOST_PROGRAMS {
            return None;
        }
        if depth == 0 {
            self.steps.set(0);
        }
        self.depth.set(depth + 1);
        Some(Turn(self))
    }

    /// One level more, if there can be so many.
    pub fn goes_in(&self) -> Option<Level<'_>> {
        let levels = self.levels.get();
        if levels >= MOST_LEVELS {
            return None;
        }
        self.levels.set(levels + 1);
        Some(Level(Some(self)))
    }

    /// One command more. It only counts while a program runs: what somebody types can be inside
    /// each other too, as with an alias, and that ends when its line is too long.
    pub fn commands(&self) -> Option<Level<'_>> {
        if self.depth.get() == 0 {
            return Some(Level(None));
        }
        self.goes_in()
    }

    /// Counts one more step. Without one left, whatever runs ends.
    pub fn step(&self) -> Steps {
        let steps = self.steps.get();
        if steps >= MOST_STEPS {
            return Steps::None;
        }
        self.steps.set(steps + 1);
        if steps + 1 == MOST_STEPS {
            Steps::Last
        } else {
            Steps::More
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// However many are inside each other already. The limits themselves are compared with the C++ server.
    #[kani::proof]
    fn what_somebody_types_does_not_count() {
        let running = Running {
            depth: Cell::new(kani::any()),
            levels: Cell::new(kani::any()),
            steps: Cell::new(kani::any()),
        };
        let (runs, levels) = (running.depth.get() > 0, running.levels.get());
        let goes = running.commands();
        assert!(goes.is_some() == (!runs || levels < MOST_LEVELS));
        let counts = goes.is_some() && runs;
        assert!(running.levels.get() == if counts { levels + 1 } else { levels });
        kani::cover!(!runs && levels == MOST_LEVELS, "typed");
        kani::cover!(counts, "of a program");
        kani::cover!(goes.is_none(), "too deep");
        drop(goes);
        assert!(running.levels.get() == levels);
    }
}
