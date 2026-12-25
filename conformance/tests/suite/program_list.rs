//! `programs.tsv` against the server that was built. The list is of the Linux build.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;

use conformance::compile::Build;
use conformance::inventory::updating;
use conformance::program_list::{path, rows, shown, text};
use conformance::{repo, world};
use game::gods::listings;
use game::world::live::World;
use game::world::template;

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

/// `mpstat` for each kind of monster by its number, by all its names and by the first of them, and for
/// what is no number and no name.
#[test]
fn a_god_reads_the_programs_of_each_monster() {
    let files = world::files(&repo().join("lib"));
    let world = World::new(template::load(&files).unwrap().definitions);
    let mut arguments: Vec<Vec<u8>> = Vec::new();
    for kind in world.monster_kinds().iter() {
        // One has the end of a line in its names, which nobody can type.
        let names = String::from_utf8_lossy(kind.name.as_bytes()).replace('\n', " ");
        let names = names.trim_start().as_bytes();
        let first = names.split(|byte| *byte == b' ').next().unwrap_or_default();
        let number = kind.number.0.to_string();
        arguments.extend([number.into_bytes(), names.to_vec(), first.to_vec()]);
    }
    let odd = [
        "",
        " ",
        "  3009",
        "3009 guard",
        "3009x",
        "03009",
        "+3009",
        "-1",
        "0",
        "2.guard",
        "guard.",
        "GUARD",
        "nobody at all",
        "31999",
        "4294970305",
        "99999999999999999999",
    ];
    arguments.extend(odd.map(|argument| argument.as_bytes().to_vec()));
    let arguments: Vec<&[u8]> = arguments.iter().map(|argument| &argument[..]).collect();

    let theirs = shown(Build::Normal, &arguments);
    let mut with_programs = [0; 2];
    for (argument, theirs) in arguments.iter().zip(&theirs) {
        let ours = listings::shown(&world, argument);
        let text = |listing: &Option<Vec<u8>>| {
            // A letter for each byte.
            let text = listing.iter().flatten().map(|byte| char::from(*byte));
            let text: String = text.collect();
            // Kind 8005 has an empty line before its names. The server reads the names for its table in
            // another way than those of the monster, and has one end of a line less there.
            text.replacen("Mob: [\n\n\r", "Mob: [\n\r", 1)
        };
        assert_eq!(
            ours.is_some(),
            theirs.is_some(),
            "{}",
            argument.escape_ascii()
        );
        assert_eq!(text(&ours), text(theirs), "{}", argument.escape_ascii());
        let has = |what: &[u8]| {
            ours.iter()
                .any(|text| text.windows(what.len()).any(|w| w == what))
        };
        with_programs[0] += u32::from(has(b"Type: ["));
        with_programs[1] += u32::from(has(b"Num Args: ["));
    }
    // There are 413 and 55 of these.
    assert!(
        with_programs.iter().all(|count| *count > 50),
        "{with_programs:?}"
    );
}
