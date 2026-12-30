//! One comparison for many skills, which goes on until each has shown all that it can.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt::{self, Debug};

use conformance::properties::{Reply, search};
use ephyra::Gen;
use game::skills::Skill;

use crate::{cover, reaches};

/// Which skills bring these outcomes, by the code of the server. They are used again until each
/// outcome has come up, so whoever adds one says of whom it is.
#[derive(Clone, Copy)]
pub enum Brings {
    /// One of these skills. What another one brings does not count.
    These(&'static [Skill], &'static [&'static str]),
    /// Every one that is compared, or nearly.
    Each(&'static [&'static str]),
}

/// How often one outcome came up.
struct Outcome {
    /// None if each can bring it.
    by: Option<&'static [Skill]>,
    times: BTreeMap<Skill, u32>,
}

impl Outcome {
    fn is_of(&self, skill: Skill) -> bool {
        self.by.is_none_or(|by| by.contains(&skill))
    }

    fn times(&self) -> u32 {
        self.times.values().sum()
    }

    /// Whom somebody has named for it, and who never brought it. After many cases the name is wrong.
    fn idle(&self) -> impl Iterator<Item = Skill> {
        let named = self.by.unwrap_or(&[]).iter().copied();
        named.filter(|skill| !self.times.contains_key(skill))
    }
}

/// How often somebody read each text of each skill, and how often each outcome came up.
pub struct Seldom {
    texts: BTreeMap<(Skill, &'static str), u32>,
    outcomes: BTreeMap<&'static str, Outcome>,
}

impl Seldom {
    pub fn new(
        texts: impl IntoIterator<Item = (Skill, &'static str)>,
        outcomes: &[Brings],
    ) -> Seldom {
        let all = outcomes.iter().flat_map(|brings| {
            let (by, outcomes) = match *brings {
                Brings::Each(outcomes) => (None, outcomes),
                Brings::These(by, outcomes) => (Some(by), outcomes),
            };
            outcomes.iter().map(move |outcome| (*outcome, by))
        });
        let mut outcomes = BTreeMap::new();
        for (outcome, by) in all {
            let before = outcomes.insert(
                outcome,
                Outcome {
                    by,
                    times: BTreeMap::new(),
                },
            );
            assert!(before.is_none(), "{outcome} is there twice");
        }
        Seldom {
            texts: texts.into_iter().map(|text| (text, 0)).collect(),
            outcomes,
        }
    }

    /// Of one case of this skill: what somebody read, and what came of it. Whatever nobody waits for,
    /// or not of this skill, does not count.
    pub fn notes(&mut self, skill: Skill, read: &[String], came: Vec<&str>) {
        // The keys are ordered by skill, then by text. Even if several
        // people read the same words, count them once for this case.
        for ((of, text), times) in self.texts.range_mut((skill, "")..) {
            if *of != skill {
                break;
            }
            if read.iter().any(|read| read == text) {
                *times += 1;
            }
        }
        for outcome in came {
            if let Some(outcome) = self.outcomes.get_mut(outcome)
                && outcome.is_of(skill)
            {
                *outcome.times.entry(skill).or_default() += 1;
            }
        }
    }

    /// Whether this skill still has something to show.
    fn is_wanted(&self, skill: Skill) -> bool {
        let mut texts = self.texts.iter();
        let mut outcomes = self.outcomes.values();
        outcomes.any(|outcome| outcome.times() == 0 && outcome.is_of(skill))
            || texts.any(|((of, _), times)| *of == skill && *times == 0)
    }

    fn never(&self) -> Vec<String> {
        let texts = self.texts.iter().filter(|(_, times)| **times == 0);
        let texts = texts.map(|((skill, text), _)| format!("{skill:?}: {text}"));
        let outcomes = { self.outcomes.iter() }.filter(|(_, outcome)| outcome.times() == 0);
        let outcomes = outcomes.map(|(what, outcome)| match outcome.by {
            None => (*what).to_owned(),
            Some(by) => format!("{by:?}: {what}"),
        });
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
        for (what, outcome) in &self.outcomes {
            let mut by = outcome.by.unwrap_or(all).iter();
            let absent = by.find(|skill| !all.contains(skill));
            assert!(
                absent.is_none(),
                "{what} is of {absent:?}, who is not in {name}"
            );
        }
        let least = search::initial(all.len());
        let done = Cell::new(0);
        let mut next = (least, all.to_vec());
        let wanted = |survey: &Self| {
            let skills = all.iter().copied();
            skills
                .filter(|skill| survey.is_wanted(*skill))
                .collect::<Vec<_>>()
        };
        // One after another they come up, so it hardly ever needs more than half of these.
        for number in 1..=search::ROUNDS {
            let (cases_now, of) = next;
            let label = search::label(name, number, &search::ids(&of));
            let end = done.get() + cases_now;
            let mut left = None;
            reaches(&[&label], cases_now, cases(of), |case| {
                compare(&mut self, case);
                done.set(done.get() + 1);
                cover(true, label.as_str());
                if done.get() != end {
                    return Reply::Compared;
                }
                let pending = wanted(&self);
                let ids = search::ids(&pending);
                left = Some(pending);
                Reply::StillDue(ids)
            });
            // An unlogged run can request more or fewer cases than the plan.
            let again = if done.get() == end {
                left.unwrap()
            } else {
                wanted(&self)
            };
            // Whoever asked for fewer cases, or for one again, gets no others.
            if again.is_empty() || done.get() < least {
                break;
            }
            next = (search::MORE, again);
        }
        // For who measures it, with `--nocapture`.
        eprintln!("{name}: {} cases\n{self}", done.get());
        let never = self.never();
        assert!(done.get() < least || never.is_empty(), "never: {never:#?}");
    }
}

impl fmt::Display for Seldom {
    /// How often each came up, the rarest first, and which skills have not brought what they are named for.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texts = { self.texts.iter() }
            .map(|((skill, text), times)| (*times, format!("{skill:?}: {text}")));
        let outcomes =
            { self.outcomes.iter() }.map(|(what, outcome)| (outcome.times(), (*what).to_owned()));
        let idle = self.outcomes.iter().flat_map(|(what, outcome)| {
            let idle = outcome.idle();
            idle.map(move |skill| (0, format!("{what}, by {skill:?}")))
        });
        let mut all: Vec<_> = texts.chain(outcomes).chain(idle).collect();
        all.sort();
        all.iter()
            .try_for_each(|(times, what)| writeln!(f, "{times} times: {}", what.trim_end()))
    }
}
