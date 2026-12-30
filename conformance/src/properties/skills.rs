//! Monster skills are compared by unnamed workers. The two suite tests
//! partition the available skills, even when the jobs finish out of order.

use std::collections::BTreeMap;

use game::skills::Skill;

use super::{Property, Ran, completed};
use crate::monsters::abilities::{ALL, CASES, DOING, available, choice};

pub const PEACE: &str = "abilities::doing::what_a_monster_can_choose_in_peace";
pub const FIGHT: &str = "abilities::doing::what_a_monster_chooses_only_in_a_fight";

pub fn choices() -> (Vec<Skill>, Vec<Skill>) {
    let all = available();
    let peaceful = ALL.iter().flat_map(|(_, with)| with.in_peace);
    all.into_iter()
        .partition(|what| peaceful.clone().any(|set| set.contains(what)))
}

pub fn expected(what: Skill) -> &'static [&'static str] {
    // Three things that a druid can do say nothing.
    let is_silent = [Skill::Sunray, Skill::CreepingDoom, Skill::Geyser].contains(&what);
    match what {
        // Whatever is read of a stab belongs to the blow.
        Skill::Backstab => &["it names whom it attacks"],
        Skill::LayHands => &[
            "somebody sees it do something",
            "it heals itself",
            "the god behind it is not in the room",
        ],
        // The damage of a cry is what makes it known, unless it also paralyses somebody.
        Skill::WarCry => &["it names whom it attacks"],
        _ if is_silent => &[],
        _ => &["somebody sees it do something"],
    }
}

pub(super) fn check(rows: &[Property], ran: &Ran) -> Result<(), String> {
    let (peace, fight) = choices();
    let mut pending = BTreeMap::new();
    for (test, skills) in [(PEACE, peace), (FIGHT, fight)] {
        if completed(test, ran) {
            for skill in skills {
                pending.insert(choice(skill), skill);
            }
        }
    }
    for row in rows {
        let name = &row.test;
        if !name.starts_with(DOING) && !row.outcomes.keys().any(|key| key.starts_with(DOING)) {
            continue;
        }
        let Some(skill) = pending.remove(name) else {
            return Err(format!("{name}: repeated skill or wrong job"));
        };
        let labels = expected(skill);
        if !row
            .at
            .starts_with("conformance/tests/suite/abilities/doing.rs:")
            || row.asked != CASES
            || row.skill() != Some(name)
            || row.outcomes.len() != labels.len() + 1
            || labels
                .iter()
                .any(|&label| !row.outcomes.contains_key(label))
        {
            return Err(format!("{name}: wrong skill comparison"));
        }
    }
    if let Some((name, _)) = pending.first_key_value() {
        return Err(format!("{name}: missing skill comparison"));
    }
    Ok(())
}
