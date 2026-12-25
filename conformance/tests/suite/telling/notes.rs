//! Players write down bugs, ideas and typos: `game::notes` must answer and write what the server's own
//! `do_bug`, `do_idea` and `do_typo` do.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::{fs, iter};

use conformance::scratch_for_process;
use game::notes::Note;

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

const NOTES: [(&str, Note); 3] = [
    ("bug", Note::Bug),
    ("idea", Note::Idea),
    ("typo", Note::Typo),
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
