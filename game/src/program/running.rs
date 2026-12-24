//! How much programs can do before they end.

use std::cell::Cell;

use super::{MOST_PROGRAMS, MOST_STEPS};

/// How many programs run inside each other, and how much they have done since the first of them
/// began.
///
/// There is one for all programs of the game, in [`super::Programs`], and it never leaves this
/// part. So whatever a program starts, by whatever way, counts for the same limit, and nothing
/// that the rest of the game does can begin a new count.
#[derive(Debug, Default)]
pub(super) struct Running {
    depth: Cell<u32>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_so_many_run_inside_each_other() {
        let running = Running::default();
        let turns: Vec<_> = std::iter::from_fn(|| running.starts()).collect();
        assert_eq!(turns.len(), MOST_PROGRAMS as usize);
        drop(turns);
        assert!(running.starts().is_some());
    }

    #[test]
    fn all_that_a_program_starts_counts_for_the_same_limit() {
        let running = Running::default();
        let first = running.starts();
        for _ in 1..MOST_STEPS {
            let inside = running.starts();
            assert_eq!(running.step(), Steps::More);
            drop(inside);
        }
        let inside = running.starts();
        assert_eq!(running.step(), Steps::Last);
        assert_eq!(running.step(), Steps::None);
        drop(inside);
        assert_eq!(running.step(), Steps::None);
        drop(first);
        let _next = running.starts();
        assert_eq!(running.step(), Steps::More);
    }
}
