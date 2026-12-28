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
    /// Only between turns may a god replace a program. This includes a request
    /// that would change all programs of an owner, including a function still in use.
    pub(super) fn between<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        (self.depth.get() == 0).then(read)
    }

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

    /// Count a command of a program or one made by substituting variables. An alias alone
    /// ends at the ordinary limit on the length of a line.
    pub fn commands(&self, expanded: bool) -> Option<Level<'_>> {
        if !expanded && self.depth.get() == 0 {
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

    /// Both starting a turn and finishing one change whether the file can be read.
    /// The callback does not even open a file while a turn is still active.
    #[kani::proof]
    fn programs_change_only_between_turns() {
        let depth: u32 = kani::any();
        let running = Running {
            depth: Cell::new(depth),
            levels: Cell::new(kani::any()),
            steps: Cell::new(kani::any()),
        };
        let mut read = 0;
        let starts = running.starts();
        assert_eq!(starts.is_some(), depth < MOST_PROGRAMS);
        assert!(running.between(|| read += 1).is_none());
        assert_eq!(read, 0);
        drop(starts);
        assert_eq!(running.depth.get(), depth);
        let accepted = running.between(|| read += 1).is_some();
        assert_eq!(accepted, depth == 0);
        assert_eq!(read, if depth == 0 { 1 } else { 0 });
        kani::cover!(accepted, "the only turn ended");
        kani::cover!(depth == 1, "the caller is still running");
        kani::cover!(depth == MOST_PROGRAMS, "the refusal left the counter alone");
    }

    /// A line made from variables counts even outside a program. Plain player input keeps
    /// its existing limit. A completed command gives back exactly the level that it used.
    #[kani::proof]
    fn what_somebody_types_does_not_count() {
        let running = Running {
            depth: Cell::new(kani::any()),
            levels: Cell::new(kani::any()),
            steps: Cell::new(kani::any()),
        };
        let expanded: bool = kani::any();
        let runs = running.depth.get() > 0;
        let levels = running.levels.get();
        let goes = running.commands(expanded);
        let counts = runs || expanded;
        let below = levels < MOST_LEVELS;
        kani::cover!(!runs && !expanded && !below && goes.is_some(), "typed");
        kani::cover!(runs && goes.is_some(), "of a program");
        kani::cover!(!runs && expanded && goes.is_some(), "with variables");
        kani::cover!(!runs && expanded && !below && goes.is_none(), "full");
        kani::cover!(runs && expanded && !below && goes.is_none(), "too deep");
        assert!(goes.is_some() == (!counts || below));
        let entered = counts && below;
        assert!(running.levels.get() == if entered { levels + 1 } else { levels });
        drop(goes);
        assert!(running.levels.get() == levels);
    }
}
