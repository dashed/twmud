//! `programs.tsv` against the server that was built. The list is of the Linux build.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;

use conformance::compile::Build;
use conformance::inventory::updating;
use conformance::program_list::{path, rows, text};

/// What the programs use, what the server has and what of it never runs is in the list as it is.
#[test]
fn the_list_is_what_the_programs_use() {
    let built = rows(Build::Normal);
    let now = text(&built);
    if updating() {
        fs::write(path(), &now).unwrap();
    }
    let list = fs::read_to_string(path()).unwrap();
    let [old, new] = [&list, &now].map(|text| text.lines().collect::<BTreeSet<_>>());
    let gone = old.difference(&new).map(|line| format!("- {line}\n"));
    let come = new.difference(&old).map(|line| format!("+ {line}\n"));
    let differences: String = gone.chain(come).collect();
    assert!(
        list == now,
        "{} differs from the server:\n{differences}\nIf the change is meant, run\n  \
         INVENTORY_UPDATE=1 cargo test -p conformance program_list::the_list",
        path().display()
    );

    let mut kinds: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for row in &built {
        *kinds.entry((&row.kind, &row.state)).or_default() += 1;
    }
    let counts = kinds
        .iter()
        .filter(|((_, state), _)| !state.starts_with("is "));
    let counts = counts.map(|((kind, state), n)| format!("programs: {kind}: {n} {state}\n"));
    let summary: String = std::iter::once("\n".to_owned()).chain(counts).collect();
    std::io::stderr().write_all(summary.as_bytes()).unwrap();
}
