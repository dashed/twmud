//! From a line to a command: `game::commands` must do as `command_interpreter`, `special`,
//! `process_input` and `lookup_command` do in the server's own objects, and as
//! spec/commands.spock says.

// ephyra passes a reference to the generated type, which is a Vec here.
#![allow(clippy::ptr_arg)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use conformance::commands::{
    AWAY, Change, Event, HIDING, Head, LOGGED, Owner, PARALYSED, Program, Server, Special, World,
    interpreted,
};
use conformance::compile::{Build, driver};
use conformance::inventory;
use conformance::playable::PASSWORD;
use conformance::save::Affect;
use conformance::spock::{agrees, differs};
use ephyra::prelude::*;
use ephyra::{BoxGen, Source};
use game::commands::{
    ALIAS_TOO_LONG, Command, FROZEN, Group, Holder, LONGEST_LINE, Outcome, Refusal, Taker, Typed,
    Typing, UNKNOWN,
};

use crate::game::{GOD, enter, god, person, shown};
use crate::sweep::{ARENA, quiet_world};
use crate::{cover, reaches, spock_test};

fn program() -> &'static Path {
    static PROGRAM: OnceLock<std::path::PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("commands", Build::Normal))
}

/// The place in the table, as the driver gives it.
fn place(command: Command) -> usize {
    Command::all().position(|c| c == command).unwrap()
}

fn command(name: &str) -> Command {
    let mut all = Command::all();
    all.find(|command| command.name() == name).unwrap()
}

// ---- The table, and what a word selects ----

fn originals() -> impl Iterator<Item = Command> {
    Command::all().filter(Command::is_original)
}

/// Row by row, against the list of what the server has registered, in its order. That list is
/// compared with the running server by `inventory`.
#[test]
fn the_table_is_the_servers() {
    use game::commands::Handler;
    use server::game::Called;
    use server::missing;

    let rows = inventory::list();
    let rows = rows.iter().filter(|row| row.kind == inventory::COMMAND);
    let servers: Vec<_> = rows
        .map(|row| {
            let [index, handler, posture, level, ..] = &row.facts;
            let privilege = row.privilege().unwrap_or("-").to_owned();
            let name = handler.trim_start_matches("do_").replace('_', "");
            (
                row.name.clone(),
                index.clone(),
                name,
                posture.clone(),
                level.clone(),
                privilege,
            )
        })
        .collect();
    let ours: Vec<_> = originals()
        .map(|c| {
            let group = c.needs().group.map_or("-".to_owned(), |group: Group| {
                format!("{group:?}").to_lowercase()
            });
            (
                c.name().to_owned(),
                c.number().0.to_string(),
                format!("{:?}", c.handler()).to_lowercase(),
                format!("{:?}", c.needs().position),
                c.needs().level.to_string(),
                group,
            )
        })
        .collect();
    assert_eq!(ours.len(), servers.len());
    for (ours, servers) in ours.iter().zip(&servers) {
        assert_eq!(ours, servers);
    }

    // A row still exists even if its handler is missing from dispatch.
    // Ask which commands actually have an implementation, without issuing any.
    let served: BTreeSet<_> = Called::all().collect();
    let omitted: BTreeSet<_> = Command::all()
        .map(Command::handler)
        .filter(|handler| !served.contains(&Called::Command(*handler)))
        .collect();
    assert_eq!(omitted, BTreeSet::from([Handler::Ident]));
    assert!(missing::all().next().is_none());
}

/// Every word that begins a command, and every one that is the first not to: such a beginning
/// with any other byte after it. Any other word goes on after one of the latter, and neither
/// side looks further: `find_command` stops at the first letter that leads nowhere, and what
/// begins with a word that begins no name begins none either.
#[test]
fn every_word_selects_what_it_does_in_the_server() {
    let mut beginnings: Vec<Vec<u8>> = originals()
        .flat_map(|c| (0..=c.name().len()).map(move |n| c.name().as_bytes()[..n].to_vec()))
        .collect();
    beginnings.sort();
    beginnings.dedup();
    let listed = inventory::prefixes(&inventory::list());
    assert_eq!(beginnings.len(), listed.len() + 1, "and the empty word");

    let mut words = beginnings.clone();
    for beginning in &beginnings {
        words.extend((1..=255).filter_map(|byte| {
            let word = [&beginning[..], &[byte]].concat();
            beginnings.binary_search(&word).is_err().then_some(word)
        }));
    }
    let (begin, end) = words.split_at(beginnings.len());
    let longer = end
        .iter()
        .step_by(97)
        .map(|word| [word, &b"xk"[..]].concat());
    let words: Vec<_> = begin.iter().chain(end).cloned().chain(longer).collect();

    let servers = Server::new(program()).find(&words);
    for (word, servers) in words.iter().zip(&servers) {
        // Use the real lookup even for missing edges. An added command may
        // take a previously unused word, but never one that C++ recognizes.
        let found = Command::find(word).filter(Command::is_original);
        let ours = found.map(place);
        assert_eq!(ours, *servers, "{:?}", String::from_utf8_lossy(word));
        let listed = std::str::from_utf8(word).ok().and_then(|w| listed.get(w));
        let name = found.map(|c| c.name().to_owned());
        assert_eq!(name, listed.cloned().flatten());
    }
    for added in Command::all().filter(|command| !command.is_original()) {
        assert_eq!(Command::find(added.name().as_bytes()), Some(added));
    }
    let selects = servers.iter().flatten().count();
    println!("{} words, of which {selects} select a command", words.len());
    assert_eq!(selects, beginnings.len() - 1, "all but the empty word");
}

/// The words that the ticket names, and those that players know.
#[test]
fn short_words_keep_their_meaning() {
    for (word, name) in [
        ("k", "kiss"),
        ("ki", "kiss"),
        ("kil", "kil"),
        ("kill", "kill"),
        ("n", "north"),
        ("mp", "mpstat"),
        ("autos", "autosplit"),
        ("'", "'"),
    ] {
        let found = Command::find(word.as_bytes()).unwrap();
        assert_eq!(found.name(), name, "{word}");
    }
    let (stat, split) = (command("mpstat"), command("autosplit"));
    assert_eq!(stat.number(), split.number());
    assert_ne!(stat, split);
    assert_ne!(stat.handler(), split.handler());
}

// ---- A whole line ----

/// A line of somebody, with everybody who may take it.
#[derive(Clone, Debug, PartialEq)]
struct Case {
    world: World,
    line: Vec<u8>,
}

fn some_word(g: &mut Source) -> Vec<u8> {
    let commands: Vec<Command> = originals().collect();
    let mut word = match g.int(0u8..=9) {
        0 => vec![*g.pick(b"':;")],
        1 => g
            .pick(&["qqq", "!", "x", "kq", "north!", "\u{e9}t\u{e9}"])
            .as_bytes()
            .to_vec(),
        // Not refused, and often in what others hear.
        2..=5 => g
            .pick(&["look", "kill", "say", "n", "k", "afk", "get", "force"])
            .as_bytes()
            .to_vec(),
        _ => {
            let name = g.pick(&commands).name().as_bytes();
            name[..g.int(1..=name.len())].to_vec()
        }
    };
    if g.bool_with(0.1) {
        let at = g.index(word.len());
        word[at] = word[at].to_ascii_uppercase();
    }
    word
}

fn some_line(g: &mut Source) -> Vec<u8> {
    let space = |g: &mut Source| g.pick(&["", "", " ", "  ", "\t \x0b"]).as_bytes();
    let mut line = space(g).to_vec();
    if g.bool_with(0.03) {
        return line;
    }
    line.extend(some_word(g));
    if g.bool_with(0.02) {
        line.extend(vec![b'z'; g.int(200..=300)]);
    }
    if g.bool_with(0.7) {
        line.extend(space(g));
        for _ in 0..g.int(0..=3) {
            line.push(b' ');
            line.extend(some_word(g));
        }
    }
    if g.bool_with(0.1) {
        line.extend(vec![b'w'; g.int(150..=400)]);
    }
    line
}

fn heads(g: &mut Source) -> Vec<Head> {
    let word = |g: &mut Source| {
        let word = g.pick(&[
            "look", "kill", "say", "north", "kiss", "get", "grovel", "LOOK", "'",
        ]);
        Head::Text((*word).to_owned())
    };
    match g.int(0u8..=5) {
        0..=1 => vec![word(g)],
        2..=3 => vec![Head::Text("all".into()), Head::Number(0)],
        4 => vec![Head::Number(2), word(g), word(g)],
        _ => vec![Head::Text("all".into()), Head::Number(2), word(g), word(g)],
    }
}

/// What a program can do to the character.
fn done_by_a_program(g: &mut Source) -> Change {
    match g.int(0u8..=2) {
        0 => Change::Room(i64::from(g.bool_with(0.8))),
        1 => Change::Flags(*g.pick(&[0, LOGGED])),
        _ => Change::Affected(*g.pick(&[0, HIDING, PARALYSED])),
    }
}

fn done_by_a_special(g: &mut Source) -> Change {
    match g.int(0u8..=9) {
        0 => Change::Position(g.int(0..=9)),
        1 => Change::Level(g.int(0..=60)),
        2 => Change::Trust(g.int(0..=10)),
        3 => Change::Frozen(true),
        4..=6 => Change::Affected(PARALYSED),
        _ => done_by_a_program(g),
    }
}

fn owner(g: &mut Source, slot: usize) -> Owner {
    use Holder::*;
    let holder = *g.pick(&[Room, Monsters, Monsters, Floor, Carried, Worn]);
    let place = match holder {
        Worn => slot,
        Carried => 0,
        _ => usize::from(g.bool_with(0.25)),
    };
    let program = g.bool_with(0.7).then(|| Program {
        head: heads(g),
        then: g.bool_with(0.3).then(|| done_by_a_program(g)),
        goes: (holder == Monsters && g.bool_with(0.3)).then(|| g.int(0..=1)),
        returns: *g.pick(&[
            None,
            None,
            Some(0),
            Some(0),
            Some(1),
            Some(-1),
            Some(1 << 32),
        ]),
    });
    let special = g.bool_with(0.7).then(|| Special {
        then: g.bool_with(0.4).then(|| done_by_a_special(g)),
        takes: g.bool_with(0.25),
    });
    Owner {
        holder,
        place,
        program,
        special,
    }
}

/// A monster that hears every line, and may go away then.
fn goes_away(g: &mut Source) -> Owner {
    Owner {
        holder: Holder::Monsters,
        place: 0,
        program: Some(Program {
            head: vec![Head::Text("all".into()), Head::Number(0)],
            then: None,
            goes: g.bool_with(0.5).then(|| g.int(0..=1)),
            returns: *g.pick(&[None, None, None, Some(0)]),
        }),
        special: None,
    }
}

fn character(g: &mut Source) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut maybe = |g: &mut Source, p: f64, change: &dyn Fn(&mut Source) -> Change| {
        if g.bool_with(p) {
            changes.push(change(g));
        }
    };
    maybe(g, 0.1, &|g| Change::Body(g.int(1..=2)));
    maybe(g, 0.05, &|_| Change::Room(1));
    // Somebody who is away is in a room, or the C++ server crashes, and so is somebody who hides:
    // whether they are told of it depends on who sees whom, which is not decided here.
    let nowhere = g.bool_with(0.05);
    if nowhere {
        maybe(g, 1.0, &|_| Change::Room(-1));
    }
    maybe(g, 0.2, &|g| {
        let flags: &[i64] = if nowhere {
            &[LOGGED]
        } else {
            &[AWAY, LOGGED, AWAY | LOGGED]
        };
        Change::Flags(*g.pick(flags))
    });
    maybe(g, 0.25, &|g| {
        let hiding = [HIDING, HIDING, PARALYSED, HIDING | PARALYSED];
        Change::Affected(*g.pick(if nowhere { &hiding[2..3] } else { &hiding }))
    });
    maybe(g, 0.05, &|_| Change::Chameleon(true));
    maybe(g, 0.4, &|g| Change::Position(g.int(0..=10)));
    maybe(g, 0.3, &|g| Change::Trust(*g.pick(&[-1, 1, 5, 9, 10])));
    if g.bool_with(0.15) {
        // Their own rights, which count for a line that somebody else has them do.
        maybe(g, 0.3, &|g| Change::Level(g.int(0..=60)));
        maybe(g, 0.3, &|_| Change::Groups(-1));
        maybe(g, 1.0, &|_| Change::Behind(true));
    }
    maybe(g, 0.2, &|g| Change::RealTrust(*g.pick(&[-1, 1, 10])));
    maybe(g, 0.6, &|g| Change::Level(g.int(0..=60)));
    maybe(g, 0.5, &|g| {
        let one = 1i64 << g.int(0..=40);
        Change::Groups(*g.pick(&[-1, 0xffff_ffff, one, !one]))
    });
    maybe(g, 0.05, &|_| Change::Editing(true));
    maybe(g, 0.05, &|_| Change::Frozen(true));
    maybe(g, 0.05, &|_| Change::Connected(false));
    changes
}

fn valid(world: &World) -> bool {
    let rooms = |place| {
        let of = world.owners.iter().filter(|o| o.holder == Holder::Room);
        of.filter(|o| o.place == place).count()
    };
    rooms(0) <= 1 && rooms(1) <= 1
}

fn simpler(case: &Case) -> Vec<Case> {
    let mut out = Vec::new();
    let mut with = |change: &dyn Fn(&mut Case)| {
        let mut other = case.clone();
        change(&mut other);
        if other != *case {
            out.push(other);
        }
    };
    let World {
        character,
        aliases,
        owners,
        ..
    } = &case.world;
    with(&|c| c.world.is_handed_on = false);
    for n in 0..owners.len() {
        with(&|c| {
            c.world.owners.remove(n);
        });
        with(&|c| c.world.owners[n].program = None);
        with(&|c| c.world.owners[n].special = None);
        with(&|c| {
            c.world.owners[n]
                .program
                .iter_mut()
                .for_each(|p| p.then = None)
        });
        with(&|c| {
            c.world.owners[n]
                .program
                .iter_mut()
                .for_each(|p| p.goes = None)
        });
        with(&|c| {
            c.world.owners[n]
                .special
                .iter_mut()
                .for_each(|s| s.then = None)
        });
    }
    for n in 0..character.len() {
        with(&|c| {
            c.world.character.remove(n);
        });
    }
    for n in 0..aliases.len() {
        with(&|c| {
            c.world.aliases.remove(n);
        });
    }
    with(&|c| c.line.truncate(c.line.len() / 2));
    with(&|c| {
        c.line.pop();
    });
    out
}

fn cases() -> BoxGen<Case> {
    (|g: &mut Source| {
        let mut owners: Vec<Owner> = Vec::new();
        // Now and then several who hear everything are together, and some of them go away.
        let is_crowd = g.bool_with(0.15);
        for slot in 0..g.int(if is_crowd { 2..=5 } else { 0..=5 }) {
            let owner = if is_crowd {
                goes_away(g)
            } else {
                owner(g, slot)
            };
            let world = World {
                owners: [&owners[..], std::slice::from_ref(&owner)].concat(),
                ..World::default()
            };
            if valid(&world) {
                owners.push(owner);
            }
        }
        let aliases = (0..g.int(0..=3)).map(|_| {
            let word = g.pick(&[
                "k", "look", "Look", "say", "SAY", "kill", "Kill", "N", "'", "!",
            ]);
            let mut line = some_line(g);
            if g.bool_with(0.35) {
                line.extend(vec![b'v'; g.int(150..=210)]);
            }
            if line.is_empty() {
                // Nobody can give a word an empty one, and none comes out of a save.
                line.push(b' ');
            }
            (word.as_bytes().to_vec(), line)
        });
        let aliases = aliases.collect();
        let character = character(g);
        Case {
            world: World {
                character,
                aliases,
                owners,
                is_handed_on: g.bool_with(0.2),
                no_specials: false,
            },
            line: some_line(g),
        }
    })
    .with_shrink(|case: &Case, take| simpler(case).into_iter().try_for_each(take))
    .boxed()
}

const OUTCOMES: [&str; 23] = [
    "ran",
    "walked",
    "not theirs",
    "paralysed",
    "a worse position",
    "no such command",
    "frozen",
    "an empty line",
    "taken by a program of the room",
    "taken by a program of a monster",
    "taken by a program of an item",
    "taken by the room",
    "taken by a monster",
    "taken by an item",
    "an alias",
    "an alias that is too long",
    "longer than one can type",
    "came back",
    "betrayed",
    "logged",
    "ran after they were moved",
    "ran though they no longer could",
    "a monster heard it after another one had gone by itself",
];

fn note(case: &Case, outcome: Outcome, result: &conformance::commands::Result) {
    use Taker::{Program as P, Special as S};
    let ran = matches!(outcome, Outcome::Ran(_));
    let refused = |refusal| matches!(outcome, Outcome::Refused(_, r) if r == refusal);
    let item = |h| matches!(h, Holder::Floor | Holder::Carried | Holder::Worn);
    let texts: String = result
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let moved = case.world.owners.iter().any(|o| {
        let programs = o.program.as_ref().and_then(|p| p.then);
        let specials = o.special.as_ref().and_then(|s| s.then);
        [programs, specials]
            .iter()
            .flatten()
            .any(|c| matches!(c, Change::Room(1)))
    });
    let heard = |n: usize| texts.contains(&format!("program {n} "));
    let goes = |o: &Owner| o.program.as_ref().is_some_and(|p| p.goes.is_some());
    let owners = &case.world.owners;
    let after_one_that_went = (0..owners.len()).any(|n| {
        let others = &owners[n + 1..];
        let others = others.iter().zip(n + 1..);
        let mut next = others.filter(|(o, _)| o.holder == Holder::Monsters);
        goes(&owners[n]) && heard(n) && next.any(|(_, next)| heard(next))
    });
    let seen = [
        ran,
        matches!(outcome, Outcome::Ran(c) if c.number().0 <= 6),
        refused(Refusal::NotTheirs),
        refused(Refusal::Paralysed),
        matches!(outcome, Outcome::Refused(_, Refusal::Position(_))),
        outcome == Outcome::Unknown,
        outcome == Outcome::Frozen,
        outcome == Outcome::Empty,
        outcome == Outcome::Taken(P(Holder::Room)),
        outcome == Outcome::Taken(P(Holder::Monsters)),
        matches!(outcome, Outcome::Taken(P(h)) if item(h)),
        outcome == Outcome::Taken(S(Holder::Room)),
        outcome == Outcome::Taken(S(Holder::Monsters)),
        matches!(outcome, Outcome::Taken(S(h)) if item(h)),
        result.recent.matches("Shape: ").count() > 1,
        outcome == Outcome::AliasTooLong,
        ran && case.line.len() > LONGEST_LINE,
        texts.contains("return to the keyboard"),
        texts.contains("reveal"),
        !result.log.is_empty(),
        ran && moved && result.end[1] == 1,
        ran && result.end[3] & PARALYSED != 0,
        after_one_that_went,
    ];
    for (outcome, seen) in OUTCOMES.iter().zip(seen) {
        cover(seen, *outcome);
    }
}

/// The same line of the same character among the same others: who hears it, in which order, with
/// which number and which bytes, what everybody reads, what the logs keep, which handler runs, and
/// what the character is like then.
#[test]
fn a_line_goes_the_same_way() {
    let mut server = Server::new(program());
    // A word can follow the shorthand immediately. A god also has the think channel.
    let world = World {
        character: vec![Change::Level(60), Change::RealTrust(10), Change::Groups(-1)],
        ..World::default()
    };
    for line in ["'hello", ":waves", ";hello"] {
        let (outcome, ours) = interpreted(&world, line.as_bytes());
        assert_eq!(outcome, Outcome::Ran(command(&line[..1])));
        assert_eq!(ours, server.interpret(&world, line.as_bytes()).unwrap());
    }

    // Vp runs Kill through the same alias again. The crash log wraps in the middle of a line.
    let world = World {
        aliases: vec![(b"kill".to_vec(), b"Vp   Kill force".to_vec())],
        ..World::default()
    };
    let line = b" kill";
    let (outcome, ours) = interpreted(&world, line);
    assert_eq!(outcome, Outcome::Ran(command("vprint")));
    assert_eq!(
        ours.events.last(),
        Some(&Event::Text(ALIAS_TOO_LONG.into()))
    );
    let theirs = server.interpret(&world, line).unwrap();
    assert_eq!(theirs.recent.len(), 4095);
    assert_eq!(ours.recent.len(), theirs.recent.len(), "wrapped crash log");
    assert_eq!(ours, theirs);

    // The leading spaces count only on the first line. The same thirteen expansions
    // take us from just below the limit to a wrap exactly at the end and then past it.
    let world = World {
        aliases: vec![(b"x".to_vec(), b"vprint     x rabbit".to_vec())],
        ..World::default()
    };
    for (spaces, first) in ["Shape", "Shape", "hape", "ape"].iter().enumerate() {
        let line = format!("{}x {}", " ".repeat(spaces), "a".repeat(80));
        let (_, ours) = interpreted(&world, line.as_bytes());
        let theirs = server.interpret(&world, line.as_bytes()).unwrap();
        assert_eq!(theirs.recent.len(), (4094 + spaces).min(4095));
        assert!(theirs.recent.starts_with(*first));
        assert_eq!(ours, theirs);
    }

    reaches(&OUTCOMES, 12_000, cases(), |case| {
        let (outcome, ours) = interpreted(&case.world, &case.line);
        note(&case, outcome, &ours);
        let servers = server.interpret(&case.world, &case.line).unwrap();
        assert_eq!(ours, servers, "{outcome:?}");
    });
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "commands::a_line_goes_the_same_way";
    let inputs = [
        ("frozen character", "input:frozen", "command_while_frozen"),
        (
            "' : ; need no space after them",
            "input:shorthand",
            "shorthand_line",
        ),
        ("room program", "input:room_prog", "rcommand_intercept"),
        ("mob program", "input:mob_prog", "mcommand_intercept"),
        ("object program", "input:obj_prog", "ocommand_intercept"),
        ("command", "input:command", "command_dispatch"),
        ("refusal", "input:refusal", "command_refused"),
        (
            "special procedure",
            "input:special_proc",
            "special_intercept",
        ),
    ];
    let obs: Vec<_> = inputs
        .iter()
        .map(|(name, reg, trig)| {
            Observation::paired(
                "input",
                *name,
                TEST,
                *reg,
                *trig,
                "interpret_matched_12000",
                "interpret_matched_12000",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// Whether somebody may use a command depends on its position, level and group, and on what they
/// are like. So one command of each kind is tried in every position, paralysed or not, one level
/// below its own and at it, as a god or not, with its group alone and with every other one.
///
/// Three times: by somebody in their own body, by whoever is behind a body that may do everything
/// itself, and by a body that somebody else has do it while a god is in it who may do everything.
#[test]
fn who_may_use_a_command_is_the_same_in_every_case() {
    let mut kinds = BTreeMap::new();
    for command in originals() {
        let needs = command.needs();
        let group = needs.group.map(|group| group as u8);
        let kind = (needs.position as u8, needs.level, group);
        kinds.entry(kind).or_insert(command);
    }
    let mut server = Server::new(program());
    let mut came = BTreeMap::new();
    for ((_, level, group), command) in &kinds {
        let bit = group.map_or(0, |group| i64::from(1i32 << group));
        for n in 0..11 * 2 * 2 * 2 * 2 * 3 {
            let (position, n) = (n % 11, n / 11);
            let (n, way) = (n % 16, n / 16);
            let yes = |bit: i64| n >> bit & 1 != 0;
            let counts = [
                Change::Level((i64::from(*level) - i64::from(yes(1))).max(0)),
                Change::RealTrust(i64::from(yes(2))),
                Change::Groups(if yes(3) { bit } else { !bit }),
            ];
            let everything = [Change::Level(60), Change::RealTrust(10), Change::Groups(-1)];
            let behind = [Change::Behind(true)];
            let rights = match way {
                0 => counts.to_vec(),
                1 => [&everything[..], &behind, &counts].concat(),
                _ => [&counts[..], &behind, &everything].concat(),
            };
            let position = Change::Position(position);
            let paralysed = Change::Affected(if yes(0) { PARALYSED } else { 0 });
            let world = World {
                character: [vec![position, paralysed], rights].concat(),
                is_handed_on: way == 2,
                ..World::default()
            };
            let line = command.name().as_bytes();
            let (outcome, ours) = interpreted(&world, line);
            let servers = server.interpret(&world, line).unwrap();
            assert_eq!(ours, servers, "{command:?}, {world:?}: {outcome:?}");
            let kind = match outcome {
                Outcome::Refused(_, Refusal::Position(position)) => format!("{position:?}"),
                Outcome::Refused(_, refusal) => format!("{refusal:?}"),
                Outcome::Ran(_) => "ran".to_owned(),
                other => panic!("{command:?}, {world:?}: {other:?}"),
            };
            *came.entry(kind).or_insert(0) += 1;
        }
    }
    println!("{} kinds of commands: {came:?}", kinds.len());
    // Whoever is dead, incapacitated and so on up to standing is refused something for it, and
    // nobody for being mounted.
    let refused_for = came.len() - 3;
    assert_eq!(refused_for, 9, "{came:?}");
}

/// Which commands betray somebody who hides is a list of numbers, so every command is tried.
#[test]
fn every_command_betrays_whoever_hides_as_in_the_server() {
    let world = World {
        character: vec![
            // Mounted, or `dismount` is refused.
            Change::Position(10),
            Change::Level(60),
            Change::Trust(10),
            Change::Groups(-1),
            Change::Affected(HIDING),
        ],
        ..World::default()
    };
    let mut server = Server::new(program());
    let mut quiet = Vec::new();
    let mut entered = BTreeMap::new();
    for command in originals() {
        let line = command.name().as_bytes();
        let (outcome, ours) = interpreted(&world, line);
        let servers = server.interpret(&world, line).unwrap();
        assert_eq!(ours, servers, "{command:?}: {outcome:?}");
        assert_eq!(outcome, Outcome::Ran(command));
        // The driver marks the actual C++ table slot. Even commands with
        // the same handler or the same number must reach their own entry.
        let ran = servers.events.iter().find_map(|event| match event {
            Event::Ran(slot, number, _) => Some((*slot, number.0)),
            _ => None,
        });
        let name = command.name();
        let ran = ran.unwrap_or_else(|| panic!("no dispatch for {name}"));
        assert!(entered.insert(name, ran).is_none(), "twice: {name}");
        if ours.end[3] & HIDING != 0 {
            quiet.push(command.name());
        }
    }
    let inventory = inventory::list();
    let listed = inventory
        .iter()
        .filter(|row| row.kind == inventory::COMMAND);
    for (slot, row) in listed.enumerate() {
        let expected = (slot, row.facts[0].parse::<u16>().unwrap());
        assert_eq!(
            entered.remove(row.name.as_str()),
            Some(expected),
            "{}",
            row.name
        );
    }
    assert!(entered.is_empty(), "unlisted commands: {entered:?}");
    println!("{} commands do not betray: {quiet:?}", quiet.len());
    assert!(quiet.contains(&"gold") && !quiet.contains(&"kill"));
}

/// Any two, wherever they are, whatever each answers: every case there is. An order is known when it
/// is known for any two.
#[test]
fn any_two_have_their_turns_in_the_same_order() {
    use Holder::*;
    // Of what is worn, the first and the last. The others are in lists, where two can be.
    let here = [
        (Room, 0),
        (Monsters, 0),
        (Floor, 0),
        (Carried, 0),
        (Worn, 0),
        (Worn, 18),
    ];
    let next_door = [(Room, 1), (Monsters, 1), (Floor, 1)];
    let places = [&here[..], &next_door].concat();
    let mut server = Server::new(program());
    let (mut cases, mut both_asked) = (0, 0);
    for (first, second) in places
        .iter()
        .flat_map(|a| places.iter().map(move |b| (a, b)))
    {
        // Nobody wears two things in one place, and nobody is in two rooms.
        if first == second && matches!(first.0, Room | Worn) {
            continue;
        }
        for answers in 0..36 {
            let owner = |&(holder, place): &(Holder, usize), program: usize, takes: usize| Owner {
                holder,
                place,
                program: Some(Program {
                    head: vec![Head::Text("all".into()), Head::Number(0)],
                    then: None,
                    goes: None,
                    returns: [None, Some(0), Some(1)][program],
                }),
                special: Some(Special {
                    then: None,
                    takes: takes == 1,
                }),
            };
            let world = World {
                character: vec![Change::Level(60)],
                owners: vec![
                    owner(first, answers % 3, answers / 9 % 2),
                    owner(second, answers / 3 % 3, answers / 18),
                ],
                ..World::default()
            };
            let (outcome, ours) = interpreted(&world, b"kill");
            let servers = server.interpret(&world, b"kill").unwrap();
            assert_eq!(ours, servers, "{world:?}: {outcome:?}");
            let asked = |event: &&Event| matches!(event, Event::Asked(..));
            both_asked += usize::from(ours.events.iter().filter(asked).count() == 2);
            cases += 1;

            // With -s these two programs still hear the line, but neither
            // compiled procedure takes it. Try every pair of answers.
            if *first == (Room, 0) && *second == (Monsters, 0) {
                // In the normal comparison both pass the line on. In Rust
                // a nested transfer can put a file on hold in either call.
                if answers == 1 {
                    for (at, how_many) in [(Taker::Program(Room), 0), (Taker::Special(Room), 1)] {
                        let (done, events) =
                            conformance::commands::interrupted_at(&world, b"kill", at);
                        assert_eq!(done, Outcome::Taken(at));
                        assert_eq!(events.iter().filter(asked).count(), how_many);
                        assert!(!events.iter().any(|e| matches!(e, Event::Ran(..))));
                    }
                }
                let mut plain = world;
                plain.no_specials = true;
                for handed in [false, true] {
                    plain.is_handed_on = handed;
                    let (_, ours) = interpreted(&plain, b"kill");
                    assert_eq!(ours, server.interpret(&plain, b"kill").unwrap());
                    assert_eq!(ours.events.iter().filter(asked).count(), 0);
                }
            }
        }
    }
    assert_eq!(cases, (9 * 9 - 4) * 36);
    // The pairs of those who are here. Both programs let the line pass in four ways out of nine,
    // and the first special procedure in one out of two. And two monsters, or two items, have one
    // turn together: a first program that returns 0 ends it, so what the second returns is not
    // asked.
    let (pairs, with_one_turn) = (6 * 6 - 3, 1 + 4 * 4 - 2);
    assert_eq!(both_asked, pairs * 4 * 2 + with_one_turn * 2);
}

/// The order of spec/commands.spock, which is proved there for any number of programs and special
/// procedures: spock has some arrive, gives their answers one at a time, and asks both servers whose
/// turn it is. The one whose takers do not keep the line has to be noticed.
#[test]
fn both_do_what_the_spec_says() {
    spock_test("spec/commands.spock")
        .driver("commands-driver", env!("CARGO_BIN_EXE_commands-driver"))
        .env("COMMANDS", program())
        .gives(&[
            agrees("line_cpp"),
            agrees("line_rust"),
            differs("line_falls_through", "Line::ask", &["stage"]),
        ]);
}

// ---- What somebody types ----

/// What the C++ server makes of so many reads, and `Typing` of the same.
fn check_typing(server: &mut Server, reads: &[Vec<u8>]) {
    let servers = server.typed(reads);
    assert_eq!(servers.len(), reads.len());
    let mut typing = Typing::default();
    let mut sent = Vec::new();
    let mut full = false;
    // Whether a line that is too long already waits for its end, and came with a whole one.
    let mut long_waits = false;
    for (read, servers) in reads.iter().zip(servers) {
        // What does not fit stays on the connection. The zeros leave room in the buffer, so the
        // server reads on until a line has its end, the buffer is full or this was enough.
        sent.extend(read);
        let (mut typed, mut taken) = (Vec::new(), Vec::new());
        while typed.is_empty() && !sent.is_empty() && taken.len() < 4096 {
            let room = typing.room();
            let piece: Vec<u8> = sent.drain(..sent.len().min(room)).collect();
            typed = typing.receive(&piece);
            assert!(typing.room() > 0, "they are not heard again");
            taken.extend(&piece);
            if piece.iter().filter(|byte| **byte != 0).count() == room {
                full = true;
                break;
            }
        }
        let first_is_cut = matches!(typed.first(), Some(Typed::Cut(_)));
        cover(
            long_waits && first_is_cut,
            "a long line in two reads after a whole one",
        );
        let ended = taken.iter().rposition(|byte| matches!(byte, b'\r' | b'\n'));
        long_waits = ended.is_some_and(|end| taken.len() - end > 256 + 5);
        cover(
            taken.contains(&0) && typed.len() > 1,
            "lines together with a byte 0",
        );
        let of = |kind: &str| -> Vec<Vec<u8>> {
            let of_kind = servers.iter().filter(|(k, _)| k == kind);
            of_kind.map(|(_, bytes)| bytes.clone()).collect()
        };
        let mut lines = Vec::new();
        let (mut now, mut later) = (Vec::new(), Vec::new());
        for typed in typed {
            cover(matches!(typed, Typed::Cut(_)), "cut");
            cover(typed == Typed::NothingToReplace, "nothing to replace");
            match &typed {
                Typed::Line(line) => lines.push(line.to_vec()),
                Typed::Cut(line) => {
                    now.extend(typed.notice().unwrap());
                    lines.push(line.to_vec());
                }
                Typed::NothingToReplace => later.push(typed.notice().unwrap()),
            }
        }
        cover(lines.len() > 1, "lines together");
        cover(full && !lines.is_empty(), "heard again after too much");
        assert_eq!(lines, of("line"));
        assert_eq!(now, of("now").concat());
        assert_eq!(later, of("later"));
    }
}

fn reads() -> BoxGen<Vec<Vec<u8>>> {
    (|g: &mut Source| {
        (0..g.int(1..=5))
            .map(|_| {
                let mut read = Vec::new();
                for _ in 0..g.int(0..=4) {
                    match g.int(0u8..=10) {
                        0..=2 => {
                            read.extend(*g.pick(&[&b"\n"[..], b"\r\n", b"\r", b"\r\0", b"\n\n"]))
                        }
                        3 => read.extend(vec![8; g.int(1..=5)]),
                        4 => read.extend(*g.pick(&[
                            &b"!\n"[..],
                            b"^a^bc\n",
                            b"^k\n",
                            b"^^\n",
                            b"^o^\n",
                        ])),
                        5 => read.extend(vec![b'a'; g.int(245..=265)]),
                        6 => read.push(if g.bool() { 0 } else { g.int(1..=254) }),
                        // Its end comes with a later read, if at all.
                        10 => {
                            read.extend(b"say a\r");
                            read.extend(vec![b'c'; g.int(262..=400)]);
                            break;
                        }
                        7 if g.bool_with(0.3) => read.extend(vec![b'b'; g.int(3500..=5000)]),
                        _ => read.extend(*g.pick(&[&b"look"[..], b"say a", b"  ", b"kill "])),
                    }
                }
                read
            })
            .collect::<Vec<_>>()
    })
    .boxed()
}

#[test]
fn bytes_become_the_same_lines() {
    let mut server = Server::new(program());
    let outcomes = [
        "cut",
        "nothing to replace",
        "lines together",
        "heard again after too much",
        "a long line in two reads after a whole one",
        "lines together with a byte 0",
    ];
    reaches(&outcomes, 10_000, reads(), |reads| {
        check_typing(&mut server, &reads);
    });

    // Remember the corrected line when the player repeats it.
    check_typing(
        &mut server,
        &[
            b"say east\n".to_vec(),
            b"^east^west\n".to_vec(),
            b"!\n".to_vec(),
        ],
    );
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "commands::bytes_become_the_same_lines";
    shows_behaviors(
        TEST,
        &[
            Observation::paired(
                "input",
                "line",
                TEST,
                "input:line_framing",
                "bytes_to_lines",
                "lines_matched",
                "lines_matched",
            ),
            Observation::paired(
                "input",
                "! repeats the last line",
                TEST,
                "input:bang_repeat",
                "input:!",
                "lines_matched",
                "lines_matched",
            ),
            Observation::paired(
                "input",
                "^old^new changes the last line",
                TEST,
                "input:caret_subst",
                "input:^old^new",
                "lines_matched",
                "lines_matched",
            ),
        ],
    );
}

// ---- With real clients ----

const MORTAL: &str = "propmortal";

/// The lines that these bytes become when each read brings as many as the next of `sizes` says, or
/// nothing if a read had to end between two ends of a line because there was no more room.
fn lines_of(bytes: &[u8], mut sizes: impl Iterator<Item = usize>) -> Option<Vec<Typed>> {
    let is_end = |byte: &u8| matches!(byte, b'\r' | b'\n' | 0);
    let mut typing = Typing::default();
    let mut lines = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let mut to = bytes
            .len()
            .min(at + sizes.next().unwrap().clamp(1, typing.room()));
        // Ends that follow each other come together: apart, each would end a line.
        while to < bytes.len() && is_end(&bytes[to - 1]) && is_end(&bytes[to]) {
            to += 1;
        }
        if to - at > typing.room() {
            return None;
        }
        lines.extend(typing.receive(&bytes[at..to]));
        at = to;
    }
    Some(lines)
}

/// However a player's bytes are split on their way, they become the same lines: in as few reads as
/// there is room for, one by one, and in pieces of any size.
#[test]
fn reads_make_no_difference_to_the_lines() {
    let outcomes = ["cut", "nothing to replace", "more than there is room for"];
    let cases = (|g: &mut Source| {
        let sizes: Vec<usize> = (0..8)
            .map(|_| match g.int(0u8..=2) {
                0 => g.int(1..=5),
                1 => g.int(6..=300),
                _ => g.int(301..=4095),
            })
            .collect();
        (reads().generate(g).concat(), sizes)
    })
    .boxed();
    reaches(&outcomes, 10_000, cases, |(bytes, sizes)| {
        let Some(lines) = lines_of(&bytes, std::iter::repeat(usize::MAX)) else {
            return;
        };
        cover(lines.iter().any(|l| matches!(l, Typed::Cut(_))), "cut");
        cover(
            lines.contains(&Typed::NothingToReplace),
            "nothing to replace",
        );
        cover(bytes.len() > 4095, "more than there is room for");
        // One by one takes long when there are many.
        let one_by_one = (bytes.len() <= 1000).then(|| vec![1]);
        for sizes in one_by_one.into_iter().chain([sizes]) {
            if let Some(others) = lines_of(&bytes, sizes.iter().copied().cycle()) {
                assert_eq!(lines, others, "in reads of {sizes:?}");
            }
        }
    });
}

/// `vprint` and `at` hand the rest of their line to the interpreter again, which looks for an alias
/// in it once more. One that leads to itself ends all the same: each time the line is a space
/// longer, until it is too long.
#[test]
fn an_alias_that_leads_to_itself_ends() {
    let world = quiet_world("circles");
    person(&world, MORTAL, |save| save.aliases.clear());
    god(&world);
    let server = world.start();
    // Whoever is at somebody has to find them there.
    let mut mortal = enter(&server, MORTAL);
    let mut god = enter(&server, GOD);
    let at = format!("at {MORTAL} x");
    for (client, line) in [(&mut mortal, "vprint x"), (&mut god, at.as_str())] {
        client.send(format!("alias x {line}"));
        let shown = shown(client, "x");
        assert_eq!(
            shown.matches(ALIAS_TOO_LONG.trim_end()).count(),
            1,
            "{line}: {shown}"
        );
    }
    server.stop();

    let world = World {
        aliases: vec![(b"x".to_vec(), b"vprint x".to_vec())],
        ..World::default()
    };
    let (_, ours) = interpreted(&world, b"x");
    let servers = Server::new(program()).interpret(&world, b"x").unwrap();
    assert_eq!(ours, servers);
    let again = |event: &&Event| matches!(event, Event::Ran(..));
    assert!(ours.events.iter().filter(again).count() > 100, "{ours:?}");
}

/// In the game as it is, with players: a program of a room, the special procedure of a room and
/// that of a monster each take a line, and its handler does not run, whether it was typed, stood
/// behind an alias or was forced on somebody. When nobody wants the line, the handler has it.
#[test]
fn whoever_takes_a_line_keeps_it() {
    let world = quiet_world("takers");
    // The rooms where `help` has a program, and where `list` is for pets and for goods.
    let places = [
        ("propquester", 33396),
        ("proppets", 2631),
        ("propgoods", 3010),
    ];
    for (name, home) in places {
        person(&world, name, |save| {
            save.home = home;
            save.aliases.clear();
        });
    }
    person(&world, MORTAL, |_| {});
    god(&world);
    let server = world.start();
    let mut quester = enter(&server, places[0].0);
    let mut pets = enter(&server, places[1].0);
    let mut goods = enter(&server, places[2].0);
    let mut mortal = enter(&server, MORTAL);
    let mut god = enter(&server, GOD);

    let elsewhere = "Sorry, but you cannot do that here!";
    let help = shown(&mut quester, "help instructions");
    assert!(
        help.contains("instructions for the Capture the Flag"),
        "{help}"
    );
    let list = shown(&mut pets, "list");
    assert!(list.contains("Available pets are:"), "{list}");
    shown(&mut pets, "alias mine list");
    let list = shown(&mut pets, "mine");
    assert!(list.contains("Available pets are:"), "{list}");
    let forced = shown(&mut god, "force proppets list");
    assert!(forced.contains("Ok."), "{forced}");
    let list = shown(&mut pets, "");
    assert!(list.contains("Available pets are:"), "{list}");
    let list = shown(&mut goods, "list");
    assert!(!list.contains(elsewhere), "{list}");
    assert!(list.contains("You can buy:"), "{list}");
    let ran = world.handled();
    assert!(!ran.contains("help") && !ran.contains("list"), "{ran:?}");
    // The others did.
    assert!(ran.contains("alias") && ran.contains("force"), "{ran:?}");

    // The same program lets this one pass.
    let help = shown(&mut quester, "help kill");
    assert!(!help.contains("Capture the Flag"), "{help}");
    let list = shown(&mut mortal, "list");
    assert!(list.contains(elsewhere), "{list}");
    let ran = world.handled();
    assert!(ran.contains("help") && ran.contains("list"), "{ran:?}");
    server.stop();
    world.delete();
}

/// What a player reads who may not use a command is what the Rust code says, typed or forced, and
/// nothing comes of the command. A god in the body of a monster has the commands of a god.
#[test]
fn whoever_may_not_use_a_command_reads_why() {
    use rules::position::Position::*;
    let world = quiet_world("refused");
    person(&world, MORTAL, |save| {
        save.home = ARENA;
        save.aliases.clear();
    });
    person(&world, GOD, |save| {
        save.home = ARENA;
        save.trust = 9;
        save.god_info = [1, -1];
    });
    let paralysed = "propnumb";
    person(&world, paralysed, |save| {
        save.home = ARENA;
        save.affects = vec![Affect {
            kind: 64, // SPELL_PARALYSIS
            duration: 9,
            modifier: 0,
            location: 0,
            bitvector: PARALYSED.try_into().unwrap(),
        }];
    });
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    let told = |shown: &str, text: &str| {
        assert!(shown.contains(text.trim()), "{text:?} not in {shown}");
    };

    for line in ["freeze nobody", "qqq", "NORTHWARDS"] {
        told(&shown(&mut mortal, line), UNKNOWN);
    }
    let positions = [("sleep", Sleeping), ("rest", Resting), ("sit", Sitting)];
    for (command, position) in positions {
        shown(&mut mortal, "wake");
        shown(&mut mortal, "stand");
        shown(&mut mortal, command);
        let text = Refusal::Position(position).text();
        told(&shown(&mut mortal, "north"), text);
        shown(&mut god, &format!("force {MORTAL} NORTH now"));
        told(&shown(&mut mortal, ""), text);
    }
    shown(&mut mortal, "stand");

    // `score` can be used in any position, and by nobody who is frozen.
    told(&shown(&mut god, &format!("freeze {MORTAL}")), "Frozen.");
    mortal.send("score");
    mortal.expect(FROZEN.trim());
    told(&shown(&mut god, &format!("freeze {MORTAL}")), "Unfrozen.");

    // Any command brings somebody back, also the `save` that `shown` sends.
    let (away, back) = ("You are now AFK.", "You return to the keyboard.");
    mortal.send("afk");
    mortal.expect(away);
    told(&shown(&mut mortal, "score"), back);
    assert!(world.handled().contains("score"));
    mortal.send("afk");
    mortal.expect(away);
    let only_back = shown(&mut mortal, "afk");
    told(&only_back, back);
    assert!(!only_back.contains(away), "{only_back}");

    // From their save: a god who paralyses somebody by a spell fights them as well, and may kill them.
    let mut client = server.connect();
    client.log_in(paralysed, PASSWORD);
    client.send("1");
    client.send("north");
    client.expect(Refusal::Paralysed.text().trim());

    assert!(!world.handled().contains("north"), "somebody walked");
    // Which is not one for monsters.
    shown(&mut god, "switch dummy");
    let answer = shown(&mut god, "freeze nobody");
    told(&answer, "You can't seem to find anyone by that name!");
    server.stop();
    world.delete();
}

/// 254 characters are a line, and the 255th is left out.
#[test]
fn the_longest_line_is_said_in_full() {
    let world = quiet_world("longest");
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    let line = format!("{:v<LONGEST_LINE$}", "say ");
    let said = format!("You say '{}'", &line[4..]);
    let whole = shown(&mut client, &line);
    assert!(whole.contains(&said), "{whole}");
    assert!(!whole.contains("too long"), "{whole}");
    let cut = shown(&mut client, &format!("{line}w"));
    assert!(cut.contains(&said), "{cut}");
    assert!(cut.contains("Line too long. Truncated to:"), "{cut}");
    server.stop();
    world.delete();
}
