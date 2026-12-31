//! What everybody reads when somebody uses a board, and what is in its file then: `game::boards` beside
//! `board.c` (`drive/telling.c`).

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::land::{Character, Land, Room, Thing};
use conformance::movement::flag::{ACT_ISNPC, AFF_DETECT_INVISIBLE, AFF_INVISIBLE};
use conformance::places::Place;
use conformance::scratch;
use conformance::telling::{Event, Ours, PLR_CONTINUOUS, Scene, Server, Way};
use ephyra::Source;
use game::boards::{LONGEST_TEXT, MOST_MESSAGES, NotSaved};
use game::commands::CommandNumber;

use super::file;
use crate::shapes::takes_shape;
use crate::{cover, reaches};

const PEOPLE: [&str; 5] = ["ann", "ben", "zeus", "rat", "wolf"];
/// The first who is a monster, if they are not in the shape of one.
const RAT: usize = 3;
const GOD: usize = 2;
const STANDING: i64 = 8;
const APPLY_GUILD: i64 = 44;
/// `WEAR_NECK_1`
const NECK: usize = 3;
const GUILD: i32 = 3;
const KINDS: [i32; 3] = [3092, 3096, 25102];

const LOOK: u16 = 15;
const READ: u16 = 63;
const REMOVE: u16 = 66;
const WRITE: u16 = 149;

/// With the sanitizers, which notice a text that is longer than there is room for.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("telling", Build::Sanitize))
}

#[derive(Clone, Debug)]
enum Deed {
    /// The number of a command, and what is behind it.
    Types(usize, u16, Vec<u8>),
    /// Whoever writes on a board has written this.
    Posts(Vec<u8>),
    /// Whoever writes comes into this room, and is made to write there.
    WritesIn(usize),
    /// Nothing can be saved from now on, or it can again.
    Disk(bool),
}

const HEADS: [&[u8]; 7] = [
    b"hello",
    b"for $N and $n, 5$ a day",
    b"$CRred$CN",
    b"  two  words ",
    b"%s%n",
    b"\xe9t\xe9",
    b"-",
];

fn some_character(g: &mut Source, n: usize) -> Character {
    let words = PEOPLE[n];
    Character {
        room: Some(usize::from(g.bool_with(0.1))),
        words: words.into(),
        name: if n == RAT { "a brown rat" } else { words }.into(),
        body: if n < RAT { 0 } else { ACT_ISNPC },
        // Everything at once.
        flags: if g.bool_with(0.5) { PLR_CONTINUOUS } else { 0 },
        affected: match g.int(0..=9) {
            0 => AFF_INVISIBLE,
            1..=4 => AFF_DETECT_INVISIBLE,
            _ => 0,
        },
        trust: if words == "zeus" {
            *g.pick(&[1, 5, 9])
        } else {
            0
        },
        guild: if n < RAT { g.int(0..=GUILD) } else { 0 },
        seems_of_guild: if n < RAT { *g.pick(&[0, GUILD, 5]) } else { 0 },
        level: 10,
        position: STANDING,
        ..Character::default()
    }
}

/// Whoever has this on seems to be of the guild.
fn of_a_guild() -> Thing {
    Thing {
        place: Place::Worn(0, NECK),
        effects: vec![(APPLY_GUILD, GUILD.into())],
        ..Thing::default()
    }
}

fn some_scene(g: &mut Source) -> Scene {
    let mut characters: Vec<_> = (0..PEOPLE.len()).map(|n| some_character(g, n)).collect();
    // Ben or the god has taken the shape of a rat.
    let shaped = *g.pick(&[None, None, None, Some(1), Some(GOD)]);
    if let Some(who) = shaped {
        takes_shape(&mut characters, who, RAT, None);
    }
    let connections = (0..PEOPLE.len()).filter(|who| match who {
        who if shaped == Some(*who) => false,
        1 => true,
        &RAT => shaped.is_some(),
        _ => g.bool_with(0.9),
    });
    let connections = connections.map(Some).collect();
    let mut items = Vec::new();
    let mut kinds = KINDS.to_vec();
    for _ in 0..g.int(1..=2) {
        let needs = |g: &mut Source| *g.pick(&[0, 0, 0, 1, 9]);
        items.push(Thing {
            place: match g.int(0..=9) {
                0..=2 => Place::Room(1),
                3 => Place::Carried(0),
                _ => Place::Room(0),
            },
            board: Some(kinds.remove(g.int(0..=kinds.len() - 1))),
            words: "board bulletin".into(),
            name: "a board".into(),
            values: [needs(g), needs(g), needs(g), *g.pick(&[0, 0, 0, GUILD])],
            ..Thing::default()
        });
    }
    if g.bool_with(0.3) {
        items.push(of_a_guild());
    }
    Scene {
        land: Land {
            rooms: vec![Room::default(); 2],
            characters,
            items,
            ..Land::default()
        },
        connections,
        ..Scene::default()
    }
}

/// What a board has in the beginning.
#[derive(Clone, Debug)]
enum File {
    /// Nobody has written on it yet.
    None,
    /// This, and so many damaged ones have been put aside before.
    Has(Vec<u8>, usize),
    /// It is there, and nobody can read it.
    Unreadable,
}

fn some_file(g: &mut Source) -> File {
    let count = match g.int(0..=9) {
        0 => return File::None,
        1 => return File::Unreadable,
        2 => return File::Has(Vec::new(), 0),
        3 => MOST_MESSAGES,
        4 => MOST_MESSAGES - 1,
        _ => g.int(0..=4),
    };
    let one = (
        "/Jun 15 15:06 - Ann/  $N was here",
        "One line.\n\rAnd $CRanother$CN one.\n\r",
    );
    let mut file = file(&vec![one; count]);
    match g.int(0..=9) {
        // It is damaged.
        0 => file.truncate(g.int(1..=file.len() - 1)),
        1 => {
            let at = g.int(0..=file.len() - 1);
            file[at] = g.int(0..=u8::MAX);
        }
        // This means nothing.
        2 => file.extend(b"more"),
        _ => {}
    }
    // There is place for ten.
    File::Has(file, *g.pick(&[0, 0, 1, 9, 10]))
}

fn some_deed(g: &mut Source) -> Deed {
    let number = |g: &mut Source| {
        let numbers: [&[u8]; 12] = [
            b"1",
            b"1",
            b"1",
            b"2",
            b"3",
            b"70",
            b"99",
            b"0",
            b"-1",
            b"2nd",
            b"",
            b"4294967297",
        ];
        let number = g.pick(&numbers).to_vec();
        [&g.pick(&[&b" "[..], b" message "])[..], &number].concat()
    };
    let (command, argument) = match g.int(0..=21) {
        0..=3 => {
            let what: [&[u8]; 6] = [
                b" board",
                b" at board",
                b" Bulletin",
                b"",
                b" rat",
                b" at the board",
            ];
            (LOOK, g.pick(&what).to_vec())
        }
        4..=7 => (READ, number(g)),
        8..=10 => (REMOVE, number(g)),
        11..=14 => {
            let head = match g.int(0..=9) {
                0 => b"   ".to_vec(),
                1 => Vec::new(),
                2 => [b" ", &[b'x'; 240][..]].concat(),
                _ => [b" ", *g.pick(&HEADS)].concat(),
            };
            (WRITE, head)
        }
        15..=17 => {
            let text = match g.int(0..=3) {
                0 => Vec::new(),
                1 => vec![b'x'; LONGEST_TEXT],
                2 => b"$n says hi.\n\r\n\r5$ a day\n\r".repeat(12),
                _ => b"\xe9t\xe9\n\r".to_vec(),
            };
            return Deed::Posts(text);
        }
        18 => return Deed::Disk(g.bool_with(0.5)),
        19 | 20 => return Deed::WritesIn(g.int(0..=1)),
        _ => (*g.pick(&[LOOK - 1, WRITE + 1]), b" board".to_vec()),
    };
    Deed::Types(*g.pick(&[0, 0, 1, GOD, RAT, RAT]), command, argument)
}

/// What takes several things at once to come about, and what Ann does for it: she is made to go on at the
/// board in the other room, or reads one that is for a guild of which she only seems to be.
fn something_seldom(g: &mut Source, scene: &mut Scene) -> Vec<Deed> {
    let items = &mut scene.land.items;
    let boards = items.iter().filter(|item| item.board.is_some()).count();
    let ann = &mut scene.land.characters[0];
    match g.int(0..=17) {
        0 | 1 if boards == 2 => {
            ann.room = Some(0);
            for (room, board) in items[..2].iter_mut().enumerate() {
                board.place = Place::Room(room);
                board.values = [0; 4];
            }
            let begins = Deed::Types(0, WRITE, b" hello".to_vec());
            vec![begins, Deed::WritesIn(1)]
        }
        2 => {
            (ann.room, ann.seems_of_guild) = (Some(0), 0);
            items.truncate(1);
            items[0].place = Place::Room(0);
            items[0].values = [0, 0, 0, GUILD];
            items.push(of_a_guild());
            vec![Deed::Types(0, LOOK, b" board".to_vec())]
        }
        _ => Vec::new(),
    }
}

const OUTCOMES: [&str; 22] = [
    "a list",
    "a message is read",
    "a message is removed",
    "nobody may read that",
    "nobody may write there",
    "nobody may remove it",
    "a secret code",
    "a guild that is only worn",
    "somebody else has the pen",
    "a headline is missing",
    "somebody begins a text",
    "a text is a message",
    "a board is full",
    "an empty board",
    "no such message",
    "what is new cannot be saved",
    "a file is damaged",
    "a shape writes",
    "whoever writes is made to write elsewhere",
    "whoever writes is made to do something else",
    "nobody can read the file",
    "a god in a shape is not trusted",
];

fn covers(event: &Event) {
    let Event::Read(who, text) = event else {
        return;
    };
    let text = text.to_string();
    for (outcome, words) in [
        ("a list", "messages on the board."),
        ("a message is read", "Message 1 : "),
        ("a message is removed", "Message removed."),
        ("nobody may read that", "understand anything on the board"),
        ("nobody may write there", "Your pitiful powers"),
        ("nobody may remove it", "budge."),
        ("a secret code", "written with a secret code"),
        ("somebody else has the pen", "stolen the pen"),
        ("a headline is missing", "We must have a headline!"),
        ("somebody begins a text", "Write your message."),
        ("a board is full", "The board is full already."),
        ("an empty board", "The board is empty"),
        ("no such message", "only in your imagination"),
        (
            "what is new cannot be saved",
            "The board could not be saved",
        ),
    ] {
        cover(text.contains(words), outcome);
    }
    cover(
        *who == RAT && text.starts_with("Write your message."),
        "a shape writes",
    );
}

fn has(event: &Event, words: &str) -> bool {
    matches!(event, Event::Read(_, text) if text.to_string().contains(words))
}

/// The files in this folder, but for those with which a test keeps new ones away.
fn files_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap());
    let files = files.filter(|file| file.file_type().unwrap().is_file());
    let named = files.map(|file| {
        let name = file.file_name().into_string().unwrap();
        (name, fs::read(file.path()).unwrap())
    });
    named.collect()
}

/// How many damaged files are put aside.
fn damaged(ours: &Ours) -> usize {
    let names = ours.boards.files.all.keys();
    names.filter(|name| name.contains("damaged")).count()
}

/// While these folders are there, no new file can be.
fn set_disk(folder: &Path, is_full: bool) {
    for kind in KINDS {
        let new = folder.join(format!("{kind}.messages.tmp"));
        match (is_full, new.is_dir()) {
            (true, false) => fs::create_dir(new).unwrap(),
            (false, true) => fs::remove_dir(new).unwrap(),
            _ => {}
        }
    }
}

/// Only one can write on a board at a time, so there is room for what they write. If that were not so, the
/// board would not take it: with one message more, no server could read its file.
#[test]
fn a_full_board_takes_no_more() {
    let name = format!("{}.messages", KINDS[0]);
    let person = |words: &str| Character {
        room: Some(0),
        words: words.into(),
        name: words.into(),
        level: 10,
        position: STANDING,
        ..Character::default()
    };
    let scene = Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![person("ann"), person("ben")],
            items: vec![Thing {
                place: Place::Room(0),
                board: Some(KINDS[0]),
                words: "board".into(),
                ..Thing::default()
            }],
            ..Land::default()
        },
        connections: vec![Some(0), Some(1)],
        ..Scene::default()
    };
    let mut ours = Ours::new(&scene);
    let almost_full = file(&vec![("/one/", "One.\n\r"); MOST_MESSAGES - 1]);
    ours.boards.files.all.insert(name.clone(), almost_full);
    let ended = [0, 1].map(|who| {
        ours.at_board(who, CommandNumber(WRITE), b" more");
        ours.boards.takes_from(who).ends(b"More.\n\r".to_vec())
    });
    let [first, second] = ended;
    let (boards, files) = (&mut ours.boards.boards, &mut ours.boards.files);
    let added = boards.add(first, files).report(|line| files.log.push(line));
    assert_eq!(added, Ok(()));
    let full = files.all[&name].clone();
    let added = boards
        .add(second, files)
        .report(|line| files.log.push(line));
    assert_eq!(added, Err(NotSaved));
    assert_eq!(files.all[&name], full);
}

/// After any commands by anybody, everybody has read the same in both servers, the same people write,
/// and the files of the boards are the same, byte for byte. That is so for a file that was damaged, and
/// while nothing can be saved, as well. Only the log has other words.
#[test]
fn everybody_reads_the_same_of_a_board() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let mut scene = some_scene(g);
        let files = KINDS.map(|kind| (kind, some_file(g)));
        let first = something_seldom(g, &mut scene);
        let deeds = (0..g.int(4..=16)).map(|_| some_deed(g));
        let deeds: Vec<_> = first.into_iter().chain(deeds).collect();
        (scene, files, deeds)
    };
    reaches(&OUTCOMES, 1500, scenes, |(scene, files, deeds)| {
        let folder = scratch("boards");
        let mut ours = Ours::new(&scene);
        let mut before = 0;
        for (kind, file) in files {
            let name = format!("{kind}.messages");
            match file {
                File::None => {}
                File::Has(file, kept) => {
                    before += kept;
                    let aside = (1..=kept).map(|n| (format!("{name}.damaged.{n}"), Vec::new()));
                    for (name, file) in aside.chain([(name.clone(), file)]) {
                        fs::write(folder.join(&name), &file).unwrap();
                        ours.boards.files.all.insert(name, file);
                    }
                }
                // It leads to itself. If a server put another one in its place, that would be a file.
                File::Unreadable => {
                    symlink(&name, folder.join(&name)).unwrap();
                    ours.boards.files.unreadable.insert(name);
                }
            }
        }
        server.has_boards_in(&folder);
        server.lay_out(&scene);
        for deed in deeds {
            let kept = damaged(&ours);
            let writers = ours.boards.writers();
            let (we, they) = match &deed {
                // Whoever writes types no commands, but somebody can make them do one.
                Deed::Types(who, command, argument) => {
                    let command = CommandNumber(*command);
                    let we = ours.at_board(*who, command, argument);
                    let is_made_to = writers.contains(who) && we.contains(&Event::Takes);
                    cover(is_made_to, "whoever writes is made to do something else");
                    (we, server.at_board(*who, command, argument))
                }
                Deed::WritesIn(room) => {
                    let Some(who) = writers.first() else { continue };
                    let come = Way::Alone;
                    assert_eq!(ours.come(come, *who, *room), server.come(come, *who, *room));
                    let (command, headline) = (CommandNumber(WRITE), b" more");
                    let we = ours.at_board(*who, command, headline);
                    let begins = we.iter().any(|event| has(event, "Write your message."));
                    cover(begins, "whoever writes is made to write elsewhere");
                    (we, server.at_board(*who, command, headline))
                }
                Deed::Posts(text) => {
                    let Some(who) = writers.first() else { continue };
                    cover(true, "a text is a message");
                    (ours.posts(*who, text), server.posts(*who, text))
                }
                Deed::Disk(is_full) => {
                    ours.boards.files.is_full = *is_full;
                    set_disk(&folder, *is_full);
                    continue;
                }
            };
            let land = &scene.land;
            assert_eq!(we, they, "{deed:?} with {:?}", land.items);
            assert_eq!(ours.boards.files.all, files_in(&folder), "after {deed:?}");
            // The log of the server is not seen here, but ours has a line for whatever went wrong. Of a
            // file that nobody could read or put aside it says once that nothing is saved.
            let is_lost = |event: &Event| has(event, "could not be saved");
            let went_wrong = they.iter().any(is_lost) || damaged(&ours) > kept;
            assert!(!went_wrong || !ours.boards.files.log.is_empty(), "{deed:?}");
            they.iter().for_each(covers);
            if land.characters[RAT].shape_of == Some(GOD) {
                let refusals = [
                    "understand anything on the board",
                    "Your pitiful powers",
                    "budge.",
                ];
                // The god is trusted with as much as that in their own body.
                let boards = || land.items.iter().filter(|item| item.board.is_some());
                let is_refused = |(need, words): (usize, &str)| {
                    let refused =
                        |event: &Event| matches!(event, Event::Read(RAT, _)) && has(event, words);
                    boards().all(|board| board.values[need] <= 1) && they.iter().any(refused)
                };
                let is_refused = refusals.into_iter().enumerate().any(is_refused);
                cover(is_refused, "a god in a shape is not trusted");
            }
            let seems = scene
                .land
                .items
                .last()
                .is_some_and(|item| item.board.is_none());
            let is_ann = |event: &Event| matches!(event, Event::Read(0, _));
            let has_guild = |n: usize| scene.land.items[n].values[3] == GUILD;
            let only = scene.land.items.iter().filter(|item| item.board.is_some());
            let only = only.count() == 1
                && has_guild(0)
                && scene.land.characters[0].seems_of_guild != GUILD;
            let reads = they.iter().any(is_ann) && they.contains(&Event::Takes);
            let is_secret = |event: &Event| has(event, "secret code");
            let hers = matches!(deed, Deed::Types(0, ..));
            let worn = hers && seems && only && reads && !they.iter().any(is_secret);
            cover(worn, "a guild that is only worn");
        }
        cover(damaged(&ours) > before, "a file is damaged");
        let could_not = |line: &String| line.contains("Can't read ") && line.contains(".messages:");
        let unread = ours.boards.files.log.iter().any(could_not);
        cover(unread, "nobody can read the file");
        fs::remove_dir_all(folder).unwrap();
    });
    assert!(NotSaved::TEXT.starts_with("The board could not be saved"));
    conformance::inventory::behavior::shows_behaviors(
        "boards::said::everybody_reads_the_same_of_a_board",
        &[conformance::inventory::behavior::Observation::paired(
            "save",
            "boards",
            "boards::said::everybody_reads_the_same_of_a_board",
            "save:boards",
            "board_write_and_read",
            "board_files_matched",
            "board_files_matched",
        )],
    );
}
