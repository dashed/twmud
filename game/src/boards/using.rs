//! What somebody does in front of a board: `look`, `read`, `write` and `remove`.

use super::{BoardNumber, Boards, Draft, MOST_MESSAGES, Needs, NotSaved, Shelf};
use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, first_that_counts, is_space, number};
use crate::find::is_named;
use crate::find::unseen::real_names;
use crate::telling::{Act, Attention, Pages, Phrase, Stage, Telling, To};
use crate::world::live::{CharacterId, ItemId, Place, World};

/// What a board needs besides the world and its players.
pub trait Boarding: Stage + Pages {
    /// The boards, and where their files are.
    fn boards(&mut self) -> (&mut Boards, impl Shelf);
    /// Whether anybody has a text for this board that has not ended:
    /// [`Sessions::writes_on`](crate::session::Sessions::writes_on).
    fn is_written_on(&self, board: BoardNumber) -> bool;
    /// What somebody types from now on is the text of this.
    fn begins(&mut self, who: CharacterId, draft: Draft);
    /// The time where the server is, as `ctime` writes it.
    fn clock(&mut self) -> Vec<u8>;
}

/// The commands that a board listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Looks,
    Reads,
    Removes,
    Writes,
}

impl Does {
    const ALL: [(CommandNumber, Does); 4] = [
        (CommandNumber::of("look"), Does::Looks),
        (CommandNumber::of("read"), Does::Reads),
        (CommandNumber::of("remove"), Does::Removes),
        (CommandNumber::of("write"), Does::Writes),
    ];

    fn of(number: CommandNumber) -> Option<Does> {
        let mut all = Does::ALL.into_iter();
        all.find_map(|(one, does)| (one == number).then_some(does))
    }
}

const SECRET: &str =
    "This board is all written with a secret code which you can not understand.\n\r";
const UNREADABLE: &str = "For some reason, you can't understand anything on the board.\r\n";
const EMPTY: &str = "The board is empty!\n\r";
const IMAGINED: &str = "That message exists only in your imagination..\n\r";

/// Somebody has typed one of the commands for boards, and this behind it. Whether the first board in
/// their room takes it: the special procedure `board`.
pub fn hears(
    game: &mut impl Boarding,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let Some(does) = Does::of(command) else {
        return false;
    };
    let Some((board, item)) = board_near(game.world(), who) else {
        return false;
    };
    let needs = opened(game, board, item);
    if game.attention(who) == Attention::Away {
        return false;
    }
    // Also one that an effect or a thing only makes them seem to be in.
    let guild = game.world().numbers_of(who).map(|numbers| numbers.guild);
    if needs.guild != 0 && guild != Some(needs.guild) {
        game.tell(who, SECRET);
        return true;
    }
    let trust = game.world().rank(who).trust;
    match does {
        Does::Looks => looks(game, who, board, trust >= needs.read, argument),
        Does::Reads => reads(game, who, board, trust >= needs.read, argument),
        Does::Removes => removes(game, who, board, trust >= needs.remove, argument),
        Does::Writes => {
            writes(game, who, board, trust >= needs.write, argument);
            true
        }
    }
}

fn board_near(world: &World, who: CharacterId) -> Option<(BoardNumber, ItemId)> {
    let mut floor = world.items_in(Place::Room(world.room_of(who)?));
    floor.find_map(|item| Some((BoardNumber::of(world.item(item)?.number())?, item)))
}

fn opened(game: &mut impl Boarding, board: BoardNumber, item: ItemId) -> Needs {
    let values = game.world().item(item).map(|item| item.values);
    let (boards, mut shelf) = game.boards();
    let needs = boards
        .open(board, values.unwrap_or_default(), &mut shelf)
        .needs;
    drop(shelf);
    tells_gods(game);
    needs
}

/// What went wrong with a file: the log and gods have it before anything else is said.
fn tells_gods(game: &mut impl Boarding) {
    let said = game.boards().0.has_said();
    for line in said {
        all_gods_read(game, &line);
    }
}

/// `board_show_board`
fn looks(
    game: &mut impl Boarding,
    who: CharacterId,
    board: BoardNumber,
    may: bool,
    argument: &[u8],
) -> bool {
    let (word, _) = first_that_counts(argument);
    if word.is_empty() || !is_named(&word, b"board bulletin") {
        return false;
    }
    if !may {
        puzzled(game, who);
        return true;
    }
    game.act(&Act::new("$n studies the board.", who).hidden(), To::Room);
    let messages = game.boards().0.messages(board);
    let mut text =
        b"This is a bulletin board. Usage: READ/REMOVE <messg #>, WRITE <header>\n\r".to_vec();
    if messages.is_empty() {
        text.extend(b"The board is empty.\n\r");
    } else {
        let count = messages.len();
        text.extend(format!("There are {count} messages on the board.\n\r").bytes());
    }
    for (message, n) in messages.iter().zip(1..) {
        text.extend(format!("{n:<2} : ").bytes());
        text.extend([message.head(), b"\n\r"].concat());
    }
    game.page(who, &text);
    true
}

/// Which message a player means, counted from 1. None if it is no number that the board listens to.
fn message_number(argument: &[u8]) -> Option<i32> {
    let (word, _) = first_that_counts(argument);
    word.first().filter(|byte| byte.is_ascii_digit())?;
    number(&word).filter(|number| *number != 0)
}

/// The place of a message, if there is one with this number.
fn place_of(messages: usize, number: i32) -> Result<usize, &'static str> {
    if messages == 0 {
        return Err(EMPTY);
    }
    let place = usize::try_from(number).ok().and_then(|n| n.checked_sub(1));
    place.filter(|place| *place < messages).ok_or(IMAGINED)
}

/// `board_display_msg`
fn reads(
    game: &mut impl Boarding,
    who: CharacterId,
    board: BoardNumber,
    may: bool,
    argument: &[u8],
) -> bool {
    let Some(number) = message_number(argument) else {
        return false;
    };
    if !may {
        puzzled(game, who);
        return true;
    }
    let messages = game.boards().0.messages(board);
    let message = place_of(messages.len(), number).map(|place| messages[place].clone());
    let message = match message {
        Ok(message) => message,
        Err(why) => {
            game.tell(who, why);
            return true;
        }
    };
    let seen = Phrase::from("$n reads message ")
        .words(number.to_string().as_bytes())
        .then(" titled : ")
        .words(message.head())
        .then(".");
    game.act(&Act::new(seen, who).hidden(), To::Room);
    let first = format!("Message {number} : ");
    let text = [
        first.as_bytes(),
        message.head(),
        b"\n\r\n\r",
        message.text(),
    ]
    .concat();
    game.page(who, &text);
    true
}

/// `board_remove_msg`
fn removes(
    game: &mut impl Boarding,
    who: CharacterId,
    board: BoardNumber,
    may: bool,
    argument: &[u8],
) -> bool {
    let Some(number) = message_number(argument) else {
        return false;
    };
    let count = game.boards().0.messages(board).len();
    let place = match place_of(count, number) {
        Ok(place) => place,
        Err(why) => {
            game.tell(who, why);
            return true;
        }
    };
    if !may {
        game.tell(
            who,
            "You try with all your might to remove a message but it won't budge.\n\r",
        );
        let seen = "$n tugs on a message on the board but can not manage to remove it.";
        game.act(&Act::new(seen, who).hidden(), To::Room);
        return true;
    }
    let (boards, mut shelf) = game.boards();
    let saved = boards.remove(board, place, &mut shelf);
    drop(shelf);
    tells_gods(game);
    game.tell(who, "Message removed.\n\r");
    let seen = Phrase::from("$n just removed message ")
        .words(number.to_string().as_bytes())
        .then(".");
    game.act(&Act::new(seen, who), To::Room);
    if saved == Err(NotSaved) {
        game.tell(who, NotSaved::TEXT);
    }
    true
}

/// `board_write_msg`
fn writes(
    game: &mut impl Boarding,
    who: CharacterId,
    board: BoardNumber,
    may: bool,
    argument: &[u8],
) {
    if game.boards().0.messages(board).len() >= MOST_MESSAGES {
        return game.tell(who, "The board is full already.\n\r");
    }
    if !may {
        return game.tell(
            who,
            "Your pitiful powers can not put a mark on this board.\n\r",
        );
    }
    if game.is_written_on(board) {
        return game.tell(
            who,
            "Sorry, but someone has stolen the pen.. wait a few minutes.\n\r",
        );
    }
    let start = argument.iter().position(|byte| !is_space(*byte));
    let Some(headline) = start.map(|start| &argument[start..]) else {
        return game.tell(who, "We must have a headline!\n\r");
    };
    // The month, the day, the hour and the minute.
    let clock = game.clock();
    let time = clock.get(4..16).unwrap_or(&clock);
    let name = real_names(game.world(), who);
    let head = [&b"/"[..], time, b" - ", name, b"/  ", headline].concat();
    game.tell(
        who,
        "Write your message. Terminate with an @ at the beginning.\n\r \tof a blank line.\n\r\n\r",
    );
    game.act(
        &Act::new("$n starts to write a message.", who).hidden(),
        To::Room,
    );
    game.begins(who, Draft { board, head });
}

fn puzzled(game: &mut impl Boarding, who: CharacterId) {
    game.tell(who, UNREADABLE);
    let seen = "$n looks at the board and gets a puzzled look on $s face.";
    game.act(&Act::new(seen, who), To::Room);
}
