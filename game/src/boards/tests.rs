//! A board with its file in memory. What the C++ server does is compared in `conformance`.

use std::cell::Cell;
use std::collections::BTreeMap;

use rules::install::Disk;

use super::file::{Damage, Problem, read, write};
use super::*;

/// Files by their names, of which none can be written if the disk is full.
#[derive(Default)]
struct Files {
    all: BTreeMap<String, Vec<u8>>,
    is_full: Cell<bool>,
    log: Vec<String>,
}

struct New<'a> {
    files: &'a mut Files,
    name: String,
    new: Vec<u8>,
}

impl New<'_> {
    fn may(&self) -> Result<(), &'static str> {
        match self.files.is_full.get() {
            true => Err("No space left on device"),
            false => Ok(()),
        }
    }
}

impl Disk for New<'_> {
    type Error = &'static str;

    fn create(&mut self) -> Result<(), &'static str> {
        self.may()
    }

    fn write(&mut self, save: &[u8]) -> Result<(), &'static str> {
        self.new = save.to_vec();
        self.may()
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        self.may()
    }

    fn swap(&mut self) -> Result<(), &'static str> {
        self.files.all.insert(self.name.clone(), self.new.clone());
        Ok(())
    }

    fn flush_folder(&mut self) -> Result<(), &'static str> {
        Ok(())
    }
}

fn name(board: BoardNumber) -> String {
    format!("{board}.messages")
}

impl Shelf for Files {
    type Error = &'static str;
    type Disk<'a> = New<'a>;

    fn read(&mut self, board: BoardNumber) -> Result<Option<Vec<u8>>, &'static str> {
        Ok(self.all.get(&name(board)).cloned())
    }

    fn also_call(&mut self, board: BoardNumber, behind: &str) -> Result<bool, &'static str> {
        let file = self.all[&name(board)].clone();
        let other = name(board) + behind;
        let is_new = !self.all.contains_key(&other);
        self.all.entry(other).or_insert(file);
        Ok(is_new)
    }

    fn disk(&mut self, board: BoardNumber) -> New<'_> {
        New {
            files: self,
            name: name(board),
            new: Vec::new(),
        }
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.to_owned());
    }
}

const BOARD: BoardNumber = BoardNumber(ItemNumber(3096));

fn message(head: &str, text: &str) -> Message {
    Message::new(head.into(), text.into())
}

fn ended(head: &str) -> Ended {
    let draft = Draft {
        board: BOARD,
        head: head.into(),
    };
    draft.ends(b"Text.\n\r".to_vec())
}

/// A board as whoever comes first finds it.
fn opened(files: &mut Files) -> Boards {
    let mut boards = Boards::default();
    boards.open(BOARD, [0; 4], files);
    boards
}

#[test]
fn what_is_added_is_in_the_file() {
    let mut files = Files::default();
    let mut boards = opened(&mut files);
    for head in ["one", "two", "three"] {
        assert_eq!(boards.add(ended(head), &mut files), Ok(()));
    }
    assert_eq!(boards.remove(BOARD, 1, &mut files), Ok(()));
    let left = ["one", "three"].map(|head| message(head, "Text.\n\r"));
    assert_eq!(boards.messages(BOARD), left);
    assert_eq!(opened(&mut files).messages(BOARD), left);
    assert_eq!(files.log, Vec::<String>::new());
}

/// It is on the board all the same, and the next one saves both.
#[test]
fn a_full_disk_is_not_hidden() {
    let mut files = Files::default();
    let mut boards = opened(&mut files);
    files.is_full.set(true);
    assert_eq!(boards.add(ended("one"), &mut files), Err(NotSaved));
    assert_eq!(boards.messages(BOARD).len(), 1);
    assert_eq!(files.log.len(), 1);
    files.is_full.set(false);
    assert_eq!(boards.add(ended("two"), &mut files), Ok(()));
    assert_eq!(opened(&mut files).messages(BOARD).len(), 2);
}

/// Ten damaged files are kept, and the one after that stays as it is.
#[test]
fn no_damaged_file_is_lost() {
    let mut files = Files::default();
    let damaged = |n: usize| [&write(&[message("one", "1")])[..11], &[n as u8]].concat();
    for n in 1..=MOST_DAMAGED {
        files.all.insert(name(BOARD), damaged(n));
        assert_eq!(opened(&mut files).messages(BOARD), []);
        assert_eq!(files.all[&name(BOARD)], write(&[]));
        assert_eq!(
            files.all[&format!("{BOARD}.messages.damaged.{n}")],
            damaged(n)
        );
    }
    files.all.insert(name(BOARD), damaged(0));
    let mut boards = opened(&mut files);
    assert_eq!(boards.add(ended("new"), &mut files), Err(NotSaved));
    assert_eq!(files.all[&name(BOARD)], damaged(0));
    assert_eq!(files.all.len(), 1 + MOST_DAMAGED);
}

/// It would end the text in the file, and what is behind it would look damaged.
#[test]
fn a_message_has_no_byte_that_is_zero() {
    let with = message("a\0b", "\0one\n\r\0");
    assert_eq!(with, message("ab", "one\n\r"));
    let found = read(&write(&[with.clone(), message("c", "two")]));
    assert_eq!(found.damage, None);
    assert_eq!(found.messages, [with, message("c", "two")]);
}

#[test]
fn a_full_board_takes_no_more() {
    let mut files = Files::default();
    let mut boards = opened(&mut files);
    for n in 0..MOST_MESSAGES {
        assert_eq!(boards.add(ended(&n.to_string()), &mut files), Ok(()));
    }
    let file = files.all[&name(BOARD)].clone();
    assert_eq!(boards.add(ended("more"), &mut files), Err(NotSaved));
    assert_eq!(files.all[&name(BOARD)], file);
    assert_eq!(read(&file).damage, None);
}

/// Wherever a file is cut off, the messages that are whole before that are read.
#[test]
fn a_cut_costs_what_is_behind_it() {
    let messages = [
        message("/one/", "1\n\r"),
        message("", ""),
        message("/three/", "3"),
    ];
    let file = write(&messages);
    let ends: Vec<_> = (0..=3).map(|n| write(&messages[..n]).len()).collect();
    assert_eq!(read(&file).messages, messages);
    for cut in 1..file.len() {
        let found = read(&file[..cut]);
        let whole = ends.iter().rposition(|end| *end <= cut).unwrap_or(0);
        assert_eq!(found.messages, messages[..whole], "{cut}");
        let what = match cut {
            ..4 => Problem::NoNumber,
            _ => Problem::Message { of: 3 },
        };
        let at = if cut < 4 { cut } else { ends[whole] };
        assert_eq!(found.damage, Some(Damage { at, whole, what }), "{cut}");
    }
    assert_eq!(read(&[]).damage, None);
    for number in [-1, 71, i32::MIN, i32::MAX] {
        let mut file = file.clone();
        file[..4].copy_from_slice(&number.to_le_bytes());
        let found = read(&file);
        assert_eq!(found.damage.unwrap().what, Problem::Number(number));
        assert_eq!(found.messages, []);
    }
}
