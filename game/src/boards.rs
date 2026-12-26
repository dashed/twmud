//! Boards on which people leave messages for each other: `board.c`.
//!
//! A board is a kind of item. All items of a kind show the same messages, and there is one [file](file)
//! for them.
//!
//! # A text is no message yet
//!
//! What somebody writes is with their connection, together with its [`Draft`], and nowhere here. So
//! somebody writes on a board for exactly as long as there is a text for it. Nobody has a pen to give
//! back, and what others do with the messages meanwhile changes nothing for the writer. However the
//! text ends, it is an [`Ended`] then, and all that can be done with one is to give it to
//! [`Boards::add`]. `spec/boards.spock` proves for any number of people and texts that none is lost, or
//! comes under another name.

use std::collections::BTreeMap;
use std::fmt;

use rules::install::{Disk, install};

use crate::channels::log::{failure, not_written};
use crate::world::number::ItemNumber;

pub mod file;
mod using;

pub use using::{Boarding, hears};

/// So many messages have room on a board: `MAX_MSGS`.
pub const MOST_MESSAGES: usize = 70;
/// The most bytes of a text: `MAX_MESSAGE_LENGTH`.
pub const LONGEST_TEXT: usize = 2048;

/// The kind of item that a board is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BoardNumber(ItemNumber);

impl BoardNumber {
    /// If this is one: `spec_assign.c`.
    pub fn of(item: ItemNumber) -> Option<BoardNumber> {
        let is_one = matches!(item.0, 3092..=3099 | 3225..=3237 | 25102);
        is_one.then_some(BoardNumber(item))
    }

    pub fn item(self) -> ItemNumber {
        self.0
    }

    pub fn file(self) -> String {
        format!("{self}.messages")
    }
}

impl fmt::Display for BoardNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// How far somebody has to be trusted to do something with a board, and in which guild they have to be:
/// the values of the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Needs {
    read: i32,
    write: i32,
    remove: i32,
    /// 0 for none.
    guild: i32,
}

/// Neither its headline nor its text has a byte 0, which ends each of them in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    head: Vec<u8>,
    text: Vec<u8>,
}

impl Message {
    /// Bytes that are 0 are left out, and so is what is too long for a line or a text.
    fn new(mut head: Vec<u8>, mut text: Vec<u8>) -> Message {
        for part in [&mut head, &mut text] {
            part.retain(|byte| *byte != 0);
            part.truncate(LONGEST_TEXT);
        }
        Message { head, text }
    }

    /// With the time and the name of whoever wrote it.
    pub fn head(&self) -> &[u8] {
        &self.head
    }

    pub fn text(&self) -> &[u8] {
        &self.text
    }
}

/// Somebody writes on a board: which one, and the headline. The text is with whoever writes, and this is
/// with the text. There is no second one of it, and only [`hears`] makes one, for somebody who may write:
///
/// ```compile_fail,E0451
/// # let board = game::boards::BoardNumber::of(game::world::number::ItemNumber(3096)).unwrap();
/// let draft = game::boards::Draft { board, head: b"/A message of nobody/".to_vec() };
/// ```
///
/// ```compile_fail,E0599
/// fn twice(draft: game::boards::Draft) -> [game::boards::Draft; 2] {
///     [draft.clone(), draft]
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "somebody writes on the board"]
pub struct Draft {
    board: BoardNumber,
    head: Vec<u8>,
}

impl Draft {
    pub fn board(&self) -> BoardNumber {
        self.board
    }

    /// The text has ended, in whatever way, and this is all of it.
    pub fn ends(self, text: Vec<u8>) -> Ended {
        Ended {
            board: self.board,
            message: Message::new(self.head, text),
        }
    }
}

/// A message that is on no board yet: for [`Boards::add`].
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the message is only here"]
pub struct Ended {
    board: BoardNumber,
    message: Message,
}

/// What is on the board is not surely in its file. The reason is in the log. The next change of the
/// board saves all of it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "whoever has changed the board has to hear of it"]
pub struct NotSaved;

impl NotSaved {
    /// `BOARD_NOT_SAVED`
    pub const TEXT: &str = "The board could not be saved, and what is new on it may be gone some day.\n\r\
        Please tell a god.\n\r";
}

/// Where the files of the boards are.
pub trait Shelf {
    type Error: fmt::Display;
    type Disk<'a>: Disk<Error = Self::Error>
    where
        Self: 'a;

    /// The bytes of the file, or none if there is no file.
    fn read(&mut self, board: BoardNumber) -> Result<Option<Vec<u8>>, Self::Error>;
    /// Gives the file one more name, its own with this behind it. False if another file has that name.
    fn also_call(&mut self, board: BoardNumber, behind: &str) -> Result<bool, Self::Error>;
    /// To put a new file in the place of the old one.
    fn disk(&mut self, board: BoardNumber) -> Self::Disk<'_>;
}

impl<S: Shelf> Shelf for &mut S {
    type Error = S::Error;
    type Disk<'a>
        = S::Disk<'a>
    where
        Self: 'a;

    fn read(&mut self, board: BoardNumber) -> Result<Option<Vec<u8>>, S::Error> {
        (**self).read(board)
    }

    fn also_call(&mut self, board: BoardNumber, behind: &str) -> Result<bool, S::Error> {
        (**self).also_call(board, behind)
    }

    fn disk(&mut self, board: BoardNumber) -> S::Disk<'_> {
        (**self).disk(board)
    }
}

/// So many damaged files of one board are kept.
const MOST_DAMAGED: usize = 10;

#[derive(Clone, Debug)]
struct Board {
    needs: Needs,
    messages: Vec<Message>,
    /// Whether all that the file had is on the board, or in a file that was put aside. Otherwise nobody
    /// may write over the file.
    has_all: bool,
}

/// All boards that somebody has used since the server started.
#[derive(Clone, Debug, Default)]
pub struct Boards {
    all: BTreeMap<BoardNumber, Board>,
}

type Said = Vec<String>;

/// A board operation and the lines that belong to it. Getting its result reports the lines once.
#[must_use = "report what happened to the board"]
pub struct Report<T> {
    result: T,
    lines: Said,
}

impl<T> Report<T> {
    fn of(perform: impl FnOnce(&mut Said) -> T) -> Self {
        let mut lines = Vec::new();
        let result = perform(&mut lines);
        Self { result, lines }
    }

    pub fn report(self, tell: impl FnMut(String)) -> T {
        self.lines.into_iter().for_each(tell);
        self.result
    }
}

impl Boards {
    /// The messages of this board, the oldest first, if somebody has used it.
    pub fn messages(&self, board: BoardNumber) -> &[Message] {
        self.all.get(&board).map_or(&[], |board| &board.messages)
    }

    /// The board, with what is in its file if nobody has used it before. Whoever comes first decides
    /// what it needs.
    fn open(
        &mut self,
        number: BoardNumber,
        values: [i32; 4],
        shelf: &mut impl Shelf,
    ) -> Report<Needs> {
        Report::of(|said| {
            self.all
                .entry(number)
                .or_insert_with(|| {
                    let [read, write, remove, guild] = values;
                    let needs = Needs {
                        read,
                        write,
                        remove,
                        guild,
                    };
                    let (messages, has_all) = load(number, shelf, said);
                    Board {
                        needs,
                        messages,
                        has_all,
                    }
                })
                .needs
        })
    }

    /// A text has ended, and is a message from now on. There is room for it: while it was written,
    /// nobody else could write on this board.
    pub fn add(&mut self, ended: Ended, shelf: &mut impl Shelf) -> Report<Result<(), NotSaved>> {
        let Ended { board, message } = ended;
        // Whoever has made the draft has opened the board.
        Report::of(|said| {
            let is = self.all.get_mut(&board).ok_or(NotSaved)?;
            if is.messages.len() >= MOST_MESSAGES {
                said.push(format!("The board {board} is full, and a message is lost."));
                return Err(NotSaved);
            }
            is.messages.push(message);
            is.save(board, shelf, said)
        })
    }

    /// The message with this number goes, counted from 0.
    fn remove(
        &mut self,
        board: BoardNumber,
        number: usize,
        shelf: &mut impl Shelf,
    ) -> Report<Result<(), NotSaved>> {
        Report::of(|said| {
            let is = self.all.get_mut(&board).ok_or(NotSaved)?;
            if number < is.messages.len() {
                is.messages.remove(number);
            }
            is.save(board, shelf, said)
        })
    }
}

impl Board {
    fn save(
        &self,
        number: BoardNumber,
        shelf: &mut impl Shelf,
        said: &mut Said,
    ) -> Result<(), NotSaved> {
        if !self.has_all {
            return Err(NotSaved);
        }
        save(number, &self.messages, shelf, said)
    }
}

/// All of a board goes into its file: `board_save_board`.
fn save(
    number: BoardNumber,
    messages: &[Message],
    shelf: &mut impl Shelf,
    said: &mut Said,
) -> Result<(), NotSaved> {
    let bytes = file::write(messages);
    let failed = match install(&mut shelf.disk(number), &bytes) {
        Ok(_) => return Ok(()),
        Err(failed) => failed,
    };
    said.push(not_written(number.file(), &failed));
    Err(NotSaved)
}

/// What the file of a board has, and whether the board may write over it: `board_load_board`. Of a
/// damaged file that is what comes before the damage, and the file is put aside.
fn load(number: BoardNumber, shelf: &mut impl Shelf, said: &mut Said) -> (Vec<Message>, bool) {
    let name = number.file();
    let file = match shelf.read(number) {
        Ok(None) => return (Vec::new(), true),
        Ok(Some(file)) => file,
        Err(why) => {
            said.push(format!(
                "Can't read {name}: {}. Nothing on this board is saved.",
                failure(&why)
            ));
            return (Vec::new(), false);
        }
    };
    let file::Found { messages, damage } = file::read(&file);
    let Some(damage) = damage else {
        return (messages, true);
    };
    let count = match damage.what {
        file::Problem::NoNumber => 0,
        file::Problem::Number(n) | file::Problem::Message { of: n } => n,
    };
    said.push(format!(
        "{name} is damaged: {} of {count} messages are whole.",
        damage.whole
    ));
    let has_all = is_put_aside(number, shelf, said);
    if has_all {
        // If that fails, the damaged file has its own name still, and the next change saves it all.
        let _: Result<(), NotSaved> = save(number, &messages, shelf, said);
    }
    (messages, has_all)
}

/// Gives a damaged file one more name, which no other file has: `put_aside`.
fn is_put_aside(number: BoardNumber, shelf: &mut impl Shelf, said: &mut Said) -> bool {
    let mut why = "there are too many already".to_owned();
    for n in 1..=MOST_DAMAGED {
        let behind = format!(".damaged.{n}");
        match shelf.also_call(number, &behind) {
            Ok(true) => {
                said.push(format!(
                    "The damaged file is kept as {}{behind}.",
                    number.file()
                ));
                return true;
            }
            Ok(false) => {}
            Err(error) => {
                why = failure(&error);
                break;
            }
        }
    }
    said.push(format!(
        "Can't keep it under another name: {why}. Nothing on this board is saved until {} is away.",
        number.file()
    ));
    false
}
