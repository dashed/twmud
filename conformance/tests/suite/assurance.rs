//! ASSURANCE.md claims nothing that the evidence does not have.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use conformance::evidence::{Kind, Need, needs};
use conformance::repo;

/// A line of the table: a guarantee, and how well it is shown.
struct Row<'a> {
    id: &'a str,
    capability: &'a str,
    /// On the C++ server, and on the Rust one.
    now: [Option<u8>; 2],
    goal: u8,
    order: &'a str,
}

/// `-`, `L3` or `L3 part`.
fn level(text: &str) -> Option<u8> {
    if text == "-" {
        return None;
    }
    let number = text.strip_suffix(" part").unwrap_or(text);
    let number = number.strip_prefix('L').and_then(|n| n.parse().ok());
    match number {
        Some(number @ 1..=6) => Some(number),
        _ => panic!("{text:?} is no level"),
    }
}

fn rows(text: &str) -> Vec<Row<'_>> {
    // `| A1 | ..`
    let guarantee = |line: &&str| {
        let id = line
            .strip_prefix("| ")
            .and_then(|rest| rest.split(' ').next());
        id.is_some_and(|id| id.starts_with(['A', 'B', 'C']) && id[1..].parse::<u8>().is_ok())
    };
    let lines = text.lines().filter(guarantee);
    let row = |line| {
        let cells: Vec<_> = str::trim_matches(line, '|')
            .split('|')
            .map(str::trim)
            .collect();
        let [id, _, _, capability, cpp, rust, goal, order] = cells[..] else {
            panic!("{line}");
        };
        Row {
            id,
            capability: capability.trim_matches('`'),
            now: [level(cpp), level(rust)],
            goal: level(goal).unwrap(),
            order,
        }
    };
    lines.map(row).collect()
}

/// What is wrong with the claims of `text`.
fn problems(text: &str, evidence: &[Need]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut kinds: BTreeMap<&str, BTreeSet<Kind>> = BTreeMap::new();
    for need in evidence {
        kinds.entry(&need.capability).or_default().insert(need.kind);
    }
    let refuted = |capability| {
        let mut proofs = evidence.iter().filter(|n| n.kind == Kind::Proof);
        proofs.any(|n| n.capability == capability && n.outcome == "refuted")
    };
    let mut ids = BTreeSet::new();
    for row in rows(text) {
        let mut say = |what: &str| wrong.push(format!("{}: {what}", row.id));
        if !ids.insert(row.id) {
            say("is there twice");
        }
        if !text.contains(&format!("### {} ", row.id))
            && !text.contains(&format!("**{}** ", row.id))
            && !["done", "with each part"].contains(&row.order)
        {
            say("has no text");
        }
        let Some(there) = kinds.get(row.capability) else {
            say("its capability has no evidence");
            continue;
        };
        let ran = there.contains(&Kind::Trace) || there.contains(&Kind::Live);
        let [cpp, rust] = row.now;
        if cpp.is_some_and(|level| level > 3) {
            say("nothing proves C++ code");
        }
        for level in row.now.into_iter().flatten() {
            match level {
                1 | 2 if !there.contains(&Kind::Model) => say("no model"),
                3.. if !ran => say("nothing ran the program"),
                4 | 6 => say("say here what shows this level"),
                5 if !there.contains(&Kind::Proof) => say("no proof"),
                5 if !refuted(row.capability) => say("no proof that fails when it should"),
                _ => {}
            }
        }
        let reached = rust.is_some_and(|level| level >= row.goal);
        if reached != (row.order == "done") {
            say("is done when its goal is reached, and not before");
        }
    }
    wrong
}

fn document() -> String {
    fs::read_to_string(repo().join("ASSURANCE.md")).unwrap()
}

fn evidence() -> Vec<Need> {
    needs(&fs::read_to_string(repo().join("conformance/evidence.tsv")).unwrap()).unwrap()
}

#[test]
fn each_level_has_its_evidence() {
    let text = document();
    assert!(rows(&text).len() > 10, "the table is not found");
    assert_eq!(problems(&text, &evidence()), Vec::<String>::new());
}

/// Each kind of wrong claim is noticed, and named with its guarantee.
#[test]
fn a_claim_too_many_is_noticed() {
    let text = document();
    let evidence = evidence();
    let changed = |from: &str, to: &str| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        problems(&text.replacen(from, to, 1), &evidence)
    };
    let places = "| `places` | L3 | L3 | L5 | 1 |";
    for (from, to, expected) in [
        (places, "| `places` | L3 | L5 | L5 | done |", "A3: no proof"),
        (
            places,
            "| `places` | L5 | L3 | L5 | 1 |",
            "A3: nothing proves C++ code",
        ),
        (
            places,
            "| `nothing` | L3 | L3 | L5 | 1 |",
            "A3: its capability has no evidence",
        ),
        (
            places,
            "| `places` | L3 | L3 | L5 | done |",
            "A3: is done when its goal is reached, and not before",
        ),
        ("### A3 ", "### ", "A3: has no text"),
        ("| A4 | A handle", "| A3 | A handle", "A3: is there twice"),
    ] {
        let found = changed(from, to);
        assert!(found.contains(&expected.to_owned()), "{to}: {found:?}");
    }
    let without: Vec<Need> = evidence
        .into_iter()
        .filter(|n| n.outcome != "refuted")
        .collect();
    let found = problems(&text, &without);
    assert!(
        found.iter().any(|p| p.contains("fails when it should")),
        "{found:?}"
    );
}
