//! `programs.tsv` against the server that was built. The list is of the Linux build.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;

use conformance::compile::Build;
use conformance::inventory::updating;
use conformance::program_list::{Shown, path, rows, shown, text};
use conformance::{repo, world};
use game::gods::listings::{self, Listing, Of};
use game::world::live::World;
use game::world::template;
use game::world::text::Text;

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

/// By what somebody can ask for a kind: its number, all its names, and the first of them.
fn asked(number: i32, names: &Text) -> [Vec<u8>; 3] {
    // One monster has the end of a line in its names, which nobody can type.
    let names = String::from_utf8_lossy(names.as_bytes()).replace('\n', " ");
    let names = names.trim_start().as_bytes();
    let first = names.split(|byte| *byte == b' ').next().unwrap_or_default();
    [
        number.to_string().into_bytes(),
        names.to_vec(),
        first.to_vec(),
    ]
}

/// `mpstat`, `opstat` and `rpstat` for each kind of monster and item, for each room, and for what is no
/// number and no name.
#[test]
fn a_god_reads_all_programs() {
    let files = world::files(&repo().join("lib"));
    let world = World::new(template::load(&files).unwrap().definitions);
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
        "Bread",
        "nobody at all",
        "31999",
        "2147483648",
        "4294970305",
        "99999999999999999999",
    ];
    let odd = || odd.iter().map(|argument| argument.as_bytes().to_vec());
    let monsters = world.monster_kinds().iter();
    let monsters = monsters.flat_map(|kind| asked(kind.number.0, &kind.name));
    let items = world.item_kinds().iter();
    let items = items.flat_map(|kind| asked(kind.number.0, &kind.name));
    let rooms = world.rooms().map(|(_, room)| room.number().to_string());
    let commands = [
        ("mpstat", Of::Monsters, monsters.chain(odd()).collect()),
        ("opstat", Of::Items, items.chain(odd()).collect()),
        (
            "rpstat",
            Of::Room,
            rooms
                .map(String::into_bytes)
                .chain(odd())
                .collect::<Vec<_>>(),
        ),
    ];
    let all = commands.iter().flat_map(|(command, of, arguments)| {
        let arguments = arguments.iter();
        arguments.map(move |argument| (*command, *of, &argument[..]))
    });
    let all: Vec<(&str, Of, &[u8])> = all.collect();
    let asked: Vec<_> = all
        .iter()
        .map(|(command, _, what)| (*command, *what))
        .collect();

    // How many of them have programs in the older language and in the newer one.
    let (mut old, mut new) = (0, BTreeMap::<&str, u32>::new());
    for ((command, of, argument), theirs) in all.iter().zip(shown(Build::Normal, &asked)) {
        let ours = match listings::shown(&world, *of, argument) {
            Listing::Programs(text) => vec![Shown::Pages(text)],
            Listing::Nothing(why) => {
                let lines = why.iter().map(|line| line.as_bytes().to_vec());
                lines.map(Shown::Line).collect()
            }
        };
        let texts = |shown: &[Shown]| -> Vec<String> {
            let texts = shown.iter().map(|shown| match shown {
                Shown::Pages(text) => format!("page by page: {}", text.escape_ascii()),
                Shown::Line(text) => format!("a line: {}", text.escape_ascii()),
            });
            // Kind 8005 has an empty line before its names. The server reads the names for its table in
            // another way than those of the monster, and has one end of a line less there.
            let texts = texts.map(|text| text.replacen(r"Mob: [\n\n\r", r"Mob: [\n\r", 1));
            texts.collect()
        };
        let what = argument.escape_ascii();
        let ours = texts(&ours);
        assert_eq!(ours, texts(&theirs), "{command} {what}");
        old += u32::from(ours.iter().any(|text| text.contains("Type: [")));
        let has_new = ours.iter().any(|text| text.contains("Num Args: ["));
        *new.entry(command).or_default() += u32::from(has_new);
    }
    assert!(old > 50, "{old}");
    // Only four rooms have any.
    let few = new.values().filter(|count| **count < 4).count();
    assert!(new.len() == 3 && few == 0, "{new:?}");
}
