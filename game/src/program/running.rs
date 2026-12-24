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
    fn only_so_many_parts_are_inside_each_other() {
        let running = Running::default();
        let _first = running.starts();
        let mut levels: Vec<_> = (1..MOST_LEVELS).map_while(|_| running.goes_in()).collect();
        // A program that is started meanwhile goes on from there.
        let _second = running.starts();
        levels.extend(std::iter::from_fn(|| running.goes_in()));
        assert_eq!(levels.len(), MOST_LEVELS as usize);
        assert!(running.commands().is_none());
        levels.pop();
        assert!(running.goes_in().is_some());
        assert!(running.commands().is_some());
    }

    #[test]
    fn what_somebody_types_does_not_count() {
        let running = Running::default();
        let typed: Vec<_> = (0..=MOST_LEVELS).map(|_| running.commands()).collect();
        assert!(typed.iter().all(Option::is_some));
        let _first = running.starts();
        assert!(running.goes_in().is_some());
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
