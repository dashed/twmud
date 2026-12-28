//! What the connections need of the rest of the server: the saves, the world, and what only the
//! program around the game has.

use super::Sessions;
use super::addresses::Standing;
use super::making::{Classes, Race, Scores};
use super::password::{Hash, Password, Salt};
use super::player::{Arrival, Seat};
use crate::boards::Ended;
use crate::calendar::UnixTime;
use crate::channels::entry;
use crate::random::Chances;
use crate::save::InFile;
use crate::world::number::RoomNumber;
use crate::world::template::Notice;

/// Whether the next login finds what [`Outside::change`] was to change. A loss of power may still take it back.
pub(super) fn is_there(changed: Result<(), InFile>) -> bool {
    changed.map_or_else(InFile::has_it, |()| true)
}

/// The name of a player's character. Whether letters are capital makes no difference, so there is
/// one save and one body for each.
#[derive(Clone, Debug)]
pub struct Name(Vec<u8>);

impl Name {
    /// The longest that somebody can choose.
    pub const LONGEST: usize = 16;

    /// The name on a line that somebody types. It has letters only.
    pub fn typed(line: &[u8]) -> Option<Name> {
        let fits = (1..=Name::LONGEST).contains(&line.len());
        (fits && line.iter().all(u8::is_ascii_alphabetic)).then(|| Name(line.to_vec()))
    }

    /// As a save has it.
    pub fn saved(name: Vec<u8>) -> Name {
        Name(name)
    }

    /// With a capital letter to begin with. The others stay.
    pub(super) fn capital(mut self) -> Name {
        if let Some(first) = self.0.first_mut() {
            first.make_ascii_uppercase();
        }
        self
    }

    /// A file with the wrong name inside belongs to its filename, with
    /// one initial capital. A difference of case alone needs no correction.
    pub fn replacement_for(&self, inside: &[u8]) -> Option<Name> {
        (!inside.eq_ignore_ascii_case(self.as_bytes()))
            .then(|| Name(self.small().collect()).capital())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn small(&self) -> impl Iterator<Item = u8> {
        self.0.iter().map(u8::to_ascii_lowercase)
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Name) -> bool {
        self.0.eq_ignore_ascii_case(&other.0)
    }
}

impl Eq for Name {}

impl Ord for Name {
    fn cmp(&self, other: &Name) -> std::cmp::Ordering {
        self.small().cmp(other.small())
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Name) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The number of a room, or why there is none. `world::number::RoomNumber` once the world is here
/// (#12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room(pub i64);

impl Room {
    /// The character is in no room: it has just left the world, or was never in it.
    pub const NOWHERE: Room = Room(-1);
    /// It was saved while it was in the world, and not when it rented a room.
    pub const AUTO_SAVED: Room = Room(-2);

    pub const fn of(number: RoomNumber) -> Room {
        Room(number.0)
    }

    /// Whether this can be a room where somebody was. Some old saves have 0, which is the Void and
    /// means none. The world says whether there is one with this number.
    pub fn is_one(self) -> bool {
        self.0 > 0
    }
}

/// How a player wants to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader {
    pub colors: bool,
    /// Long texts page by page, and not all at once.
    pub pages: bool,
    /// Without an empty line after each text.
    pub compact: bool,
}

/// What a connection has to know of a character that is not in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: Name,
    pub password: Password,
    /// 0 for everybody but a god.
    pub trust: i32,
    /// Only a god who is trusted with so much sees them.
    pub unseen_below: i32,
    /// The highest of all classes.
    pub level: i32,
    /// A god lets them play no more.
    pub denied: bool,
    /// A god lets them not delete the character.
    pub protected: bool,
    pub reader: Reader,
    /// Where they rented, [`Room::AUTO_SAVED`] or [`Room::NOWHERE`].
    pub room: Room,
    /// Where they start if that is not a room.
    pub home: Room,
    /// From where they were connected the last time.
    pub host: Option<Vec<u8>>,
    pub description: Option<Vec<u8>>,
    /// Saved spells that wait for an hour while the connection is at the menu.
    pub menu: super::MenuEffects,
}

impl Account {
    /// What there is to know of somebody new.
    pub(super) fn new(name: Name, hash: Hash) -> Account {
        Account {
            name,
            password: Password::Hash(hash),
            trust: 0,
            unseen_below: 0,
            level: 0,
            denied: false,
            protected: false,
            reader: Reader {
                colors: false,
                pages: true,
                compact: false,
            },
            room: Room::NOWHERE,
            home: Room(0),
            host: None,
            description: None,
            menu: Default::default(),
        }
    }
}

pub enum Load {
    Nobody,
    /// There is a save, and it cannot be read.
    Unreadable,
    /// What is in the file, also if that has another name in it.
    Found(Account),
}

/// A character that somebody has made and that has no save yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Newcomer {
    pub name: Name,
    pub hash: Hash,
    pub race: &'static Race,
    pub female: bool,
    pub classes: Classes,
    pub scores: Scores,
    /// What somebody with a strength of 18 has more: up to 100.
    pub more_strength: i32,
    /// From -1000 to 1000.
    pub alignment: i32,
    pub gold: i32,
    pub weight: i32,
    pub height: i32,
    /// When they were born, in the time of the real world.
    pub born: UnixTime,
}

/// What somebody at the menu changes in the save.
#[derive(Clone, Debug)]
pub enum Change<'a> {
    Password(&'a Hash),
    Description(&'a [u8]),
}

/// How somebody comes into the world.
#[derive(Debug)]
pub struct Entry<'a> {
    pub arrival: Arrival,
    /// Only a new player needs this. An existing player has made their own choice.
    pub sees_colors: bool,
    pub room: Room,
    /// Where they were until now: the room of their save as they logged in, and nowhere for somebody
    /// new, and after a quit or rent in this connection. So the time at the menu heals nothing.
    pub from: Room,
    pub host: &'a [u8],
}

/// Somebody comes back to a body that is still in the world.
#[derive(Clone, Copy, Debug)]
pub struct Returning<'a> {
    pub host: &'a [u8],
    /// They have taken the character from another connection just now.
    pub took_over: bool,
}

/// What the log says when somebody comes, and `again` if their character was still in the world. It has a
/// capital letter for whoever took the character from another connection.
pub fn has_come(name: &[u8], from: Returning<'_>, again: bool) -> Vec<u8> {
    let how = match (again, from.took_over) {
        (false, false) => "connected",
        (false, true) => "Connected",
        (true, false) => "reconnected",
        (true, true) => "Reconnected",
    };
    [name, b"(", from.host, b") has ", how.as_bytes(), b"."].concat()
}

/// What somebody reads who comes back to a body that is still in the world.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Back {
    /// Whatever the world has to tell at once.
    pub told: Vec<u8>,
    /// From where they were connected before.
    pub host: Option<Vec<u8>>,
    /// What they read when they return from the Void, after the previous connection.
    pub entered: Vec<u8>,
}

/// An answer to a question for help.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Help {
    /// For [`super::Pager`].
    Long(Vec<u8>),
    /// To be read as it is.
    Short(Vec<u8>),
}

/// A character's save can no longer be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

/// Each question is answered at once, so nothing can happen between a question and its answer, and
/// no answer can come too late.
///
/// The [`Sessions`] come along whenever gods in the game may read of what happens, including
/// errors in a save. Only those playing at the time can read it.
pub trait Outside: Chances {
    // The saves (#14).

    fn load(&mut self, sessions: &mut Sessions, name: &Name) -> Load;
    /// The first save of a character, made from this host. If it cannot be written, choice 1 of
    /// the menu will find out.
    fn create(&mut self, sessions: &mut Sessions, newcomer: &Newcomer, host: &[u8]);
    /// The save has it now. Nothing else in the save changes. If it is not there for certain, what a
    /// login would find is the error.
    fn change(
        &mut self,
        sessions: &mut Sessions,
        name: &Name,
        change: Change<'_>,
    ) -> Result<(), InFile>;
    /// The save goes, with all items.
    fn delete(&mut self, sessions: &mut Sessions, account: &Account);
    /// What `find` says of this player, by their save, or nothing if they have none.
    fn saved_standing(&mut self, sessions: &mut Sessions, name: &Name) -> Option<Standing>;

    // What the program around the game has.

    /// `crypt` of the C library, or nothing if that has no answer. Then the password is wrong.
    fn crypt(&mut self, typed: &[u8], salt: Salt) -> Option<Hash>;
    fn now(&mut self) -> UnixTime;
    /// Local weekday (Sunday zero) and hour, for the server option `-l`.
    fn weekday_hour(&mut self, time: UnixTime) -> Option<(u8, u8)>;
    /// A time as `ctime` writes it where the server is, without the end of the line.
    fn ctime(&mut self, time: UnixTime) -> Vec<u8>;

    // The world (#12).

    /// Whether some kind of monster has this word in its name.
    fn is_monster(&mut self, name: &Name) -> bool;
    fn is_room(&mut self, room: Room) -> bool;
    fn help(&mut self, sessions: &mut Sessions, topic: &[u8]) -> Help;
    /// In play the game can give the same answer as for the command, including its own pages.
    /// Then the editor has nothing to send.
    fn writer_help(&mut self, sessions: &mut Sessions, _body: &Name, topic: &[u8]) -> Option<Help> {
        Some(self.help(sessions, topic))
    }
    /// One shared text in the game. None when it has gone, including its whole owner.
    fn current_text(&self, on: &super::Surface) -> Option<&[u8]>;
    /// One line or editor command has taken effect. False when the field is gone.
    fn keeps_text(&mut self, by: &Name, on: &super::Surface, text: Vec<u8>) -> bool;
    fn reader(&mut self, body: &Name) -> Reader;
    /// The character is in the world now, as its save has it, and this is what the player reads
    /// first: what the room cost, the welcome, the room. Whoever has never played starts somewhere
    /// else, where beginners do, and that is for the world to know.
    fn enter(&mut self, sessions: &mut Sessions, entry: Entry<'_>) -> Result<Vec<u8>, Unreadable>;
    /// Whether a god lets the player of this body play no more.
    fn is_denied(&mut self, body: &Name) -> bool;
    /// Nobody controls this body now. The world saves it and tells the others: that it has lost
    /// its link, or that somebody takes it over.
    fn lost_link(&mut self, sessions: &mut Sessions, seat: &Seat, taken_over: bool);
    /// Whoever was at the menu with this character has closed the connection, or it is gone. The character is
    /// not in the world, and so nobody has anything to do with them any more: `free_char`.
    fn left_the_menu(&mut self, sessions: &mut Sessions, player: &Name);
    /// What somebody has written on a board has ended, in whatever way, and is a message from now on:
    /// [`Boards::add`](crate::boards::Boards::add). They may have to be told something.
    fn posted(&mut self, sessions: &mut Sessions, ended: Ended) -> Option<Vec<u8>>;
    /// The same of a text for everybody, which may be empty: [`Ready::of`](crate::notices::Ready::of).
    fn written(&mut self, notice: Notice, text: Vec<u8>);
    /// The message of the day, or that of the gods.
    fn today(&mut self, for_gods: bool) -> Vec<u8>;
    /// Somebody controls it again.
    fn back(&mut self, sessions: &mut Sessions, seat: &Seat, from: Returning<'_>) -> Back;
    /// The log says this of a connection, and gods who play may read it.
    fn logs(&mut self, sessions: &mut Sessions, entry: entry::Entry<'_>);
    /// What `find` says of the player of this body, as it is now.
    fn standing(&mut self, body: &Name) -> Standing;
    /// These play. The one whose body came last into the world comes first, and the body of
    /// somebody in another shape is that shape.
    fn newest_first(&mut self, players: &mut Vec<Name>);
}
