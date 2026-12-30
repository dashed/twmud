//! What a search for a scene that starts each shipped trigger must have done.

use std::fmt::Write as _;

use super::{Property, Ran, calls};
use crate::programs::shipped::{self, CASES, NEVER, TEST};

pub(super) fn check(rows: &[Property], ran: &Ran) -> Result<(), String> {
    let mut attempts = calls(TEST, rows, ran)?;
    let Some(&first) = attempts.first() else {
        return Ok(());
    };
    let site = first.at.as_str();
    if !site.starts_with("conformance/tests/suite/programs/generated.rs:") {
        return Err(format!("{TEST}: unexpected source"));
    }
    // Other tests can begin and finish between two attempts. Only this test's
    // request order matters. Reconciliation has already checked uniqueness.
    attempts.sort_unstable_by_key(|row| row.call);
    let mut attempts = attempts.into_iter();
    let mut quiet = Vec::new();
    let flags = shipped::flag_zone();
    for (trial, _) in shipped::trials(&crate::world::shipped().programs) {
        if trial.by_hand(flags) {
            continue;
        }
        let limit = trial.limit();
        for number in 1..=limit {
            let label = trial.label(number);
            let Some(row) = attempts.next() else {
                return Err(format!("{label}: missing attempt"));
            };
            let only = row.outcomes.len() == 1 && row.outcomes.get(&label) == Some(&CASES);
            if row.at != site || !only {
                return Err(format!("{label}: wrong attempt"));
            }
            if row.asked != CASES
                || row.ran != CASES
                || row.seeds.len() != 1
                || row.actions.len() as u64 != CASES
            {
                return Err(format!("{label}: incomplete comparison"));
            }
            if row.actions.contains(&true) {
                if trial.quiet() {
                    return Err(format!("{label}: unexpected action"));
                }
                break;
            }
            if number == limit {
                if !trial.quiet() {
                    return Err(format!("{label}: no action"));
                }
                quiet.push(trial.key().to_owned());
            }
        }
    }
    if attempts.next().is_some() {
        return Err(format!("{TEST}: extra attempt"));
    }
    if quiet != NEVER {
        return Err(format!("{TEST}: the quiet triggers changed"));
    }
    Ok(())
}

/// Show the boundary, even for an incomplete run. The separate comparison of
/// the flag game covers team scenarios, with no assertion per trigger.
pub(super) fn exemptions() -> String {
    let mut text = String::from("\nExclusions from the generated trigger action requirement\n\n");
    let flags = shipped::flag_zone();
    for (trial, _) in shipped::trials(&crate::world::shipped().programs) {
        let key = trial.key();
        if trial.by_hand(flags) {
            writeln!(text, "- `{key}` — team game, see `{}`", shipped::FLAGS).unwrap();
        } else if trial.quiet() {
            writeln!(
                text,
                "- `{key}` — {} quiet attempts required",
                trial.limit()
            )
            .unwrap();
        }
    }
    text
}
