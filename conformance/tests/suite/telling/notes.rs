//! Players and gods write down bugs, ideas, typos and reports, and gods read them: `game::notes` must answer,
//! write and show what the server's own `do_bug`, `do_idea`, `do_typo`, `do_wizrep` and `do_viewfile` do.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::{fs, iter};

use conformance::telling::PLR_CONTINUOUS;
use conformance::{repo, scratch_for_process, world};
use game::notes::{MOST, Note};
use game::world::template::Writings;

use super::looking::{both, does, shown};
use super::*;
use crate::shapes::takes_shape;

/// A player, another one in the shape of a wolf, and a god who has borrowed a dog.
const ANN: usize = 0;
const OWN: usize = 1;
const WOLF: usize = 2;
const LENDER: usize = 3;
const DOG: usize = 4;

const FULL: &str = "/dev/full";

const NOTES: [(&str, Note); 4] = [
    ("bug", Note::Bug),
    ("idea", Note::Idea),
    ("typo", Note::Typo),
    ("wizrep", Note::Report),
];

const WORDS: [&str; 8] = [
    " the door squeaks",
    "",
    "  ",
    "\t of a tab \u{b}",
    " 100%s of $n %n",
    "\u{e9}t\u{e9}",
    " bug",
    " a text that goes on and on, as somebody has seen a lot, and wants all of it to be read by whoever \
     looks after the game, who may never have been there and has to know where it was and who was there",
];

const OUTCOMES: [&str; 5] = [
    "it is written down",
    "nothing to write",
    "a monster cannot",
    "somebody in another shape has no ideas",
    "the file cannot be written",
];

#[test]
fn each_note_is_in_its_file() {
    let monster = |name: &str| Character {
        words: name.into(),
        body: ACT_ISNPC,
        ..somebody(&format!("a {name}"))
    };
    let mut characters = vec![
        somebody("Ann"),
        somebody("Averylongnameofaplayer"),
        monster("wolf"),
        somebody("Dee"),
        monster("dog"),
    ];
    takes_shape(&mut characters, OWN, WOLF, None);
    characters[DOG].shape_of = Some(LENDER);
    let mut scene = scene(characters);
    scene.connections = [ANN, WOLF, DOG].map(Some).to_vec();

    let mut server = Server::new(program());
    // Nobody can open a folder to write into it, and on Linux there is a disk that is always full.
    let folder: fn(PathBuf) = |place| fs::create_dir(place).unwrap();
    let full: fn(PathBuf) = |place| symlink(FULL, place).unwrap();
    let ways = [Some(folder), Path::new(FULL).exists().then_some(full)];
    let closed = ways.into_iter().flatten();
    let closed = closed.flat_map(|close| NOTES.map(|note| Some((note, close))));
    for closed in iter::once(None).chain(closed) {
        let folder = scratch_for_process("notes");
        if let Some(((_, note), close)) = closed {
            close(folder.join(note.file()));
        }
        let closed = closed.map(|(note, _)| note);
        let mut ours = both(&mut server, &scene, 1);
        server.has_boards_in(&folder);
        ours.notebook.is_closed = closed.map(|(_, note)| note);
        let mut seen = Vec::new();
        for (command, note) in NOTES {
            for (who, words) in [ANN, WOLF, DOG]
                .into_iter()
                .flat_map(|who| WORDS.map(|words| (who, words)))
            {
                let read = shown(&mut server, &mut ours, &does(who, command, words));
                let read = format!("{read:?}");
                seen.extend(read.contains("Ok.").then_some(OUTCOMES[0]));
                let asks = ["Pardon", "beg your pardon", "a good idea"];
                let asks = asks.iter().any(|text| read.contains(text));
                seen.extend(asks.then_some(OUTCOMES[1]));
                let is_monster = read.contains("onster");
                seen.extend((who == DOG && is_monster).then_some(OUTCOMES[2]));
                let is_shape = who == WOLF && note == Note::Idea;
                seen.extend((is_shape && is_monster).then_some(OUTCOMES[3]));
                seen.extend(read.contains("Could not open").then_some(OUTCOMES[4]));
            }
            if closed.is_none_or(|(_, closed)| closed != note) {
                let theirs = fs::read(folder.join(note.file())).unwrap();
                assert_eq!(ours.notebook.file(note), theirs, "{note:?}");
            }
        }
        for outcome in &OUTCOMES[..if closed.is_some() { 5 } else { 4 }] {
            assert!(seen.contains(outcome), "{outcome}");
        }
    }
}

/// One who reads all at once.
fn reader() -> Scene {
    scene(vec![Character {
        flags: PLR_CONTINUOUS,
        ..somebody("Ann")
    }])
}

/// The file has room for no more than a MiB. Before patch 0366 it took each line.
#[test]
fn a_full_file_takes_no_more() {
    let folder = scratch_for_process("full-notes");
    let mut server = Server::new(program());
    let scene = reader();
    let mut ours = both(&mut server, &scene, 1);
    server.has_boards_in(&folder);
    for (command, note) in NOTES {
        // The line takes from 12 to 15 of them.
        let kept = [0, 1, 11, 12, 13, 14, 15, 16, 40].map(|left| {
            let before = vec![b'\n'; MOST as usize - left];
            fs::write(folder.join(note.file()), &before).unwrap();
            *ours.notebook.file_mut(note) = before;
            let read = shown(&mut server, &mut ours, &does(ANN, command, " a door"));
            let theirs = fs::read(folder.join(note.file())).unwrap();
            assert!(ours.notebook.file(note) == theirs, "{note:?} {left}");
            !format!("{read:?}").contains("Could not open")
        });
        assert_eq!((kept[0], kept[2], kept[8]), (false, false, true));
    }
    // As it was before there was a bound.
    let long = vec![b'\n'; MOST as usize + 1];
    fs::write(folder.join(Note::Bug.file()), &long).unwrap();
    *ours.notebook.file_mut(Note::Bug) = long;
    shown(&mut server, &mut ours, &does(ANN, "bug", " a door"));
}

/// All of it if it is no longer than 32,000 bytes with the ends of its lines, and else the last lines.
/// Before patch 0366 these were the first ones, and nobody could see what came later.
#[test]
fn the_end_of_a_file_is_shown() {
    let folder = scratch_for_process("last-notes");
    let writings = Writings::load(&world::files(&repo().join("lib")));
    let writings = writings.unwrap_or_else(|why| panic!("{why}"));
    let scene = reader();
    let mut server = Server::new(program());
    let mut ours = both(&mut server, &scene, 1);
    ours.writings = Some(&writings);
    server.has_boards_in(&folder);
    let mut seen = [0; 2];
    for line in [1, 2, 120, 700, 33_000] {
        let all = 32_000 * line / (line + 1);
        let near = |size: usize| size - 3..=size + 3;
        let sizes = [0, 1, 130, 90_000].into_iter();
        for size in sizes.chain(near(all)).chain(near(32_000)) {
            let place = |at: usize| match at % line {
                it if it == line - 1 => b'\n',
                _ => b'a' + (at / line % 26) as u8,
            };
            let file: Vec<_> = (0..size).map(place).collect();
            fs::write(folder.join(Note::Idea.file()), &file).unwrap();
            *ours.notebook.file_mut(Note::Idea) = file;
            let read = shown(&mut server, &mut ours, &does(ANN, "viewfile", "idea"));
            let is_part = format!("{read:?}").contains("Older ones are left out");
            seen[usize::from(is_part)] += 1;
        }
    }
    assert!(seen.iter().all(|times| *times > 20), "{seen:?}");
}
