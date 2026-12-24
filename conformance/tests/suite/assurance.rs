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
    /// Whether the Rust server is at the goal, and not in part only.
    reached: bool,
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

/// The cells of the lines that begin with `| A1 |`, if there are `N`.
fn lines<const N: usize>(text: &str) -> Vec<[&str; N]> {
    text.lines().filter_map(cells).collect()
}

fn cells<const N: usize>(line: &str) -> Option<[&str; N]> {
    let cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
    let id = cells.first()?.strip_prefix(['A', 'B', 'C'])?;
    id.parse::<u8>().ok()?;
    cells.try_into().ok()
}

fn rows(text: &str) -> Vec<Row<'_>> {
    let row = |[id, _, _, capability, cpp, rust, goal, order]: [_; 8]| Row {
        id,
        capability: capability.trim_matches('`'),
        now: [level(cpp), level(rust)],
        reached: level(rust) >= level(goal) && !rust.ends_with(" part"),
        order,
    };
    lines(text).into_iter().map(row).collect()
}

/// What is wrong with the line of the second table that says what carries L5 for `row`.
fn carried(row: &Row, text: &str, evidence: &[Need]) -> Vec<String> {
    let lines = lines::<4>(text);
    let line: Vec<_> = lines.iter().filter(|line| line[0] == row.id).collect();
    let [[_, proved, refuted, refused]] = line[..] else {
        return vec![format!("{} lines say what carries it", line.len())];
    };
    let names = |cell: &str| -> Vec<String> {
        let names = cell.split('`').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    };
    let mut wrong = Vec::new();
    for (cell, kind, outcome) in [
        (proved, Kind::Proof, "proved"),
        (refuted, Kind::Proof, "refuted"),
        (refused, Kind::Refused, "ok"),
    ] {
        let names = names(cell);
        // Where nothing could be written around it, there is a reason in the place of a name.
        if names.is_empty() && (kind == Kind::Proof || cell.len() < 10) {
            wrong.push(format!("nothing is {outcome}"));
        }
        for name in names {
            let is_it = |n: &Need| {
                (n.id.name.as_str(), n.capability.as_str()) == (name.as_str(), row.capability)
                    && (n.kind, n.outcome.as_str()) == (kind, outcome)
            };
            if !evidence.iter().any(is_it) {
                wrong.push(format!("{name} is not there as {outcome}"));
            }
        }
    }
    wrong
}

/// What still lets an item be nowhere, of the workflow and of the code of the world: the old
/// functions, and the flag that lets others call them. The commit that removes both takes this out.
fn old_ways(workflow: &str, world: &str) -> Vec<&'static str> {
    let flag = workflow.contains("--force-warn deprecated");
    let functions = world.contains("#[deprecated");
    let flag = flag.then_some("ci.yml lets others call old functions");
    let functions = functions.then_some("`World` has old functions");
    flag.into_iter().chain(functions).collect()
}

fn old_ways_now() -> Vec<&'static str> {
    let workflow = fs::read_to_string(repo().join(".github/workflows/ci.yml")).unwrap();
    let files = fs::read_dir(repo().join("game/src/world/live")).unwrap();
    let files = files
        .map(|file| file.unwrap().path())
        .filter(|p| p.is_file());
    let world: String = files.map(|p| fs::read_to_string(p).unwrap()).collect();
    old_ways(&workflow, &world)
}

/// What is wrong with the claims of `text`, while there are these `old_ways`.
fn problems(text: &str, evidence: &[Need], old_ways: &[&str]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut kinds: BTreeMap<&str, BTreeSet<Kind>> = BTreeMap::new();
    for need in evidence {
        kinds.entry(&need.capability).or_default().insert(need.kind);
    }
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
        let [cpp, _] = row.now;
        if cpp.is_some_and(|level| level > 3) {
            say("nothing proves C++ code");
        }
        for level in row.now.into_iter().flatten() {
            match level {
                1 | 2 if !there.contains(&Kind::Model) => say("no model"),
                3.. if !ran => say("nothing ran the program"),
                4 if !there.contains(&Kind::Refused) => say("nothing shows what does not compile"),
                5 => carried(&row, text, evidence)
                    .iter()
                    .for_each(|what| say(what)),
                6 => say("say here what shows this level"),
                _ => {}
            }
        }
        if row.id == "A3" && row.reached {
            for way in old_ways {
                say(&format!("an item can still be nowhere: {way}"));
            }
        }
        if row.reached != (row.order == "done") {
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
    let rows = rows(&text);
    assert!(rows.len() > 10, "the table is not found");
    // Nor is there anything about a level that nobody claims.
    let proved = rows.iter().filter(|row| row.now[1] == Some(5)).count();
    assert_eq!(lines::<4>(&text).len(), proved);
    let found = problems(&text, &evidence(), &old_ways_now());
    assert_eq!(found, Vec::<String>::new());
}

/// Each kind of wrong claim is noticed, and named with its guarantee.
#[test]
fn a_claim_too_many_is_noticed() {
    let text = document();
    let evidence = evidence();
    let changed = |from: &str, to: &str| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        problems(&text.replacen(from, to, 1), &evidence, &["an old one"])
    };
    let client = "| `client` | L3 part | - | L5 | 4 |";
    for (from, to, expected) in [
        (
            client,
            "| `copies` | L3 part | L4 | L5 | 4 |",
            "A10: nothing shows what does not compile",
        ),
        // There are proofs under this name, but none about who dies.
        (
            "| `life` | L3 part | L4 part | L5 | 3 |",
            "| `life` | L3 part | L5 | L5 | done |",
            "A6: 0 lines say what carries it",
        ),
        (
            "| `places` | L3 | L5 part | L5 | 1 |",
            "| `places` | L3 | L5 part | L5 | done |",
            "A3: is done when its goal is reached, and not before",
        ),
        (
            "| `places` | L3 | L5 part | L5 | 1 |",
            "| `places` | L3 | L5 | L5 | done |",
            "A3: an item can still be nowhere: an old one",
        ),
        (
            "| B6 | `game::commands::actor::proofs::who_may_use_a_command` |",
            "| B6 | `game::calendar::proofs::a_date_adds_up` |",
            "B6: game::calendar::proofs::a_date_adds_up is not there as proved",
        ),
        (
            "| B6 | `game::commands::actor::proofs::who_may_use_a_command` |",
            "| B6 | by reading |",
            "B6: nothing is proved",
        ),
        (
            "`calendar::Date - compile fail #1`",
            "",
            "B4: nothing is ok",
        ),
        (
            client,
            "| `copies` | L5 | - | L5 | 4 |",
            "A10: nothing proves C++ code",
        ),
        (
            client,
            "| `nothing` | L3 part | - | L5 | 4 |",
            "A10: its capability has no evidence",
        ),
        (
            client,
            "| `client` | L3 part | L3 | L5 | done |",
            "A10: is done when its goal is reached, and not before",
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
    let found = problems(&text, &without, &[]);
    assert!(
        found.iter().any(|p| p.ends_with("is not there as refuted")),
        "{found:?}"
    );
    for (workflow, world, ways) in [
        ("-- -D warnings", "pub fn take(", 0),
        ("-- -D warnings --force-warn deprecated", "pub fn take(", 1),
        (
            "-- -D warnings",
            "#[deprecated(note = \"\")]\npub fn take(",
            1,
        ),
    ] {
        assert_eq!(old_ways(workflow, world).len(), ways, "{workflow}, {world}");
    }
}
