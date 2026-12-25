//! One comparison for many skills, which goes on until each has shown all that it can.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt::{self, Debug};

use ephyra::Gen;
use game::skills::Skill;

use crate::reaches;

/// How often somebody read each text of each skill, and how often each outcome of all of them came up.
pub struct Seldom {
    texts: BTreeMap<(Skill, &'static str), u32>,
    outcomes: BTreeMap<&'static str, u32>,
}

impl Seldom {
    pub fn new(
        texts: impl IntoIterator<Item = (Skill, &'static str)>,
        outcomes: &[&'static str],
    ) -> Seldom {
        Seldom {
            texts: texts.into_iter().map(|text| (text, 0)).collect(),
            outcomes: outcomes.iter().map(|outcome| (*outcome, 0)).collect(),
        }
    }

    /// Of one case of this skill: what somebody read, and what came of it. Whatever nobody waits for does
    /// not count.
    pub fn notes(&mut self, skill: Skill, read: &[String], came: Vec<&str>) {
        for ((of, text), times) in &mut self.texts {
            if *of == skill && read.iter().any(|read| read == text) {
                *times += 1;
            }
        }
        for outcome in came {
            if let Some(times) = self.outcomes.get_mut(outcome) {
                *times += 1;
            }
        }
    }

    /// Whether this skill still has something to show.
    fn is_wanted(&self, skill: Skill) -> bool {
        let mut texts = self.texts.iter();
        self.outcomes.values().any(|times| *times == 0)
            || texts.any(|((of, _), times)| *of == skill && *times == 0)
    }

    fn never(&self) -> Vec<String> {
        let texts = self.texts.iter().filter(|(_, times)| **times == 0);
        let texts = texts.map(|((skill, text), _)| format!("{skill:?}: {text}"));
        let outcomes = self.outcomes.iter().filter(|(_, times)| **times == 0);
        let outcomes = outcomes.map(|(outcome, _)| (*outcome).to_owned());
        texts.chain(outcomes).collect()
    }

    /// Compares cases of all these skills, and in the end each text and each outcome has come up.
    /// Among many skills some of that comes up seldom, so those that have something left to show are
    /// used again.
    pub fn compare<G: Gen<Value: Clone + Debug> + 'static>(
        mut self,
        name: &str,
        all: &[Skill],
        cases: impl Fn(Vec<Skill>) -> G,
        mut compare: impl FnMut(&mut Seldom, G::Value),
    ) {
        const OF_EACH: u64 = 100;
        const LEAST: u64 = 1_500;
        const MORE: u64 = 300;
        let least = LEAST.max(OF_EACH * u64::try_from(all.len()).unwrap());
        let done = Cell::new(0);
        let mut next = (least, all.to_vec());
        for _ in 0..=20 {
            let (cases_now, of) = next;
            reaches(&[], cases_now, cases(of), |case| {
                compare(&mut self, case);
                done.set(done.get() + 1);
            });
            let again = all.iter().copied();
            let again: Vec<_> = again.filter(|skill| self.is_wanted(*skill)).collect();
            // Whoever asked for fewer cases, or for one again, gets no others.
            if again.is_empty() || done.get() < least {
                break;
            }
            next = (MORE, again);
        }
        // For who measures it, with `--nocapture`.
        eprintln!("{name}: {} cases\n{self}", done.get());
        let never = self.never();
        assert!(done.get() < least || never.is_empty(), "never: {never:#?}");
    }
}

impl fmt::Display for Seldom {
    /// How often each came up, the rarest first.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texts = { self.texts.iter() }
            .map(|((skill, text), times)| (times, format!("{skill:?}: {text}")));
        let outcomes =
            { self.outcomes.iter() }.map(|(outcome, times)| (times, (*outcome).to_owned()));
        let mut all: Vec<_> = texts.chain(outcomes).collect();
        all.sort();
        all.iter()
            .try_for_each(|(times, what)| writeln!(f, "{times} times: {}", what.trim_end()))
    }
}
