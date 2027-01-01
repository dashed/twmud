//! What each connection is in the middle of, from the greeting to the game and back, and which
//! connection controls which body.
//!
//! [`Sessions`] has all connections, and is the only place that knows who controls whom. The
//! program around the game tells it that somebody has connected, typed a line or is gone, and the
//! world tells it that a body has left. It gives back what each of them reads, as bytes for the
//! client. What it has to know of the saves and the world it asks an [`Outside`].
//!
//! # Who controls whom
//!
//! For each player's body in the world there is one [`Seat`], and nobody but `player.rs` can make
//! or copy one. It is either with the one connection that plays the body, or among those that are
//! adrift: bodies whose link is lost. To take a body over is to move its seat. So a body never has
//! two controllers and a connection never two bodies, and whatever an old connection still sends,
//! or its end, finds no seat: it has none, and its [`Id`] is never given again.
//! `spec/session.spock` proves this for any number of connections and bodies.
//!
//! The way through the login and the menu is drawn in `spec/login/Login.mmd`, and what becomes of
//! a body after that in `spec/body/Body.mmd`.
//!
//! # What is not here
//!
//! What a player reads in the game, but for long texts and for what they write, is the world's.
//! So are a body that is idle, the cost of a room and all that happens as somebody comes in.
//!
//! In the C++ server a connection can also control a body that is not its player's: a monster
//! (`switch`, until `return`), or another shape of the player (`ch->orig`). A seat is for the
//! player's own body, and these come with the commands and spells that do it, as does reading what
//! another player reads (`snoop`). Asking a client who its user is (`ident.c`) is off in the
//! C++ server as it is run. What the C++ server tells its gods and logs about logins comes
//! with the log.

mod addresses;
mod decide;
mod editor;
pub mod gmcp;
mod login;
mod making;
mod menu;
mod names;
mod outside;
mod pager;
mod password;
mod player;
pub(crate) mod rooms;
pub(crate) mod surface;
mod texts;

use std::collections::BTreeMap;
use std::mem;

pub use crate::color::colored;
pub use addresses::{Addresses, Standing, Unsaved};
pub use editor::{Edited, Editor};
pub use making::{CLASSES, Choice, Classes, Needs, RACES, Race, Scores, Size};
pub use menu::{MenuEffects, MenuTimer};
pub use names::Hostname;
pub use outside::{
    Account, Back, Change, Entry, Help, Load, Name, Newcomer, Outside, Reader, Returning, Room,
    Unreadable, has_come,
};
pub use pager::Pager;
pub use password::{Hash, NoPassword, Password, Salt, give as give_password};
pub use player::{Arrival, NewName, Seat};
pub use surface::Surface;

use crate::boards::{BoardNumber, Draft, LONGEST_TEXT};
use crate::channels::entry::{self, Gods, Subject};
use crate::world::template::Notice;
use login::{Asked, Named, Rolled, Sized, WithClass, WithRace, Written};
use player::{Adrift, Connected, Player, Returned};
use rooms::{Replaced, RoomText};
use texts::{MENU, MORE};

/// A connection. The number of one that is gone is not used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Id(u64);

/// The first number that a god can name a connection by. In C++ it is the descriptor, and the servers
/// that are compared with this one have those of their connections from here on: `lockstep.c`.
const FIRST_NUMBER: i32 = 40;

/// What a connection is in the middle of, with all that is known of it by then. The C++ server
/// has a number for it, `CON_` in `structs.h`, beside a character of which any part may be missing.
#[derive(Debug)]
enum Stage {
    /// They are asked for a name.
    Name,
    /// For the password of a character that nobody else is using.
    Password {
        account: Account,
        wrong: u8,
    },
    /// For the password, to take the name from a connection that is using it. If somebody is
    /// still making the character, there is no save and no password will do.
    TakeOver(Option<Account>),
    /// Whether a new name is right.
    NewName(Name),
    NewPassword(Name),
    Retype(Named),
    Race(Rolled),
    Sex(WithRace),
    Class(Sized),
    Behavior(WithClass),
    /// The character is made. It is saved when it is let in.
    Approval(Newcomer, Asked),
    /// They read the message of the day.
    News(Player),
    Menu(Player),
    /// They write a text about themselves. Until it is saved the old one stays there.
    Describing(Player, Editor, Option<Pager>),
    ChangePassword(Player),
    RetypeChange(Player, Hash),
    Deleting(Player),
    City(Player),
    /// What the player reads or writes. Only `Connected` says which body they may play.
    Playing(Busy),
    /// They have read why they cannot come in. The next line, whatever it is, ends it. Until then
    /// their name is in use.
    Refused(Option<Name>, Refusal),
}

/// Why somebody cannot come in, as far as a god sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refusal {
    /// The door is locked for them, or they typed too many wrong passwords.
    /// Any spells read for this connection last until it ends.
    Locked(MenuEffects),
    /// They are none who could play, or their save cannot be read.
    Closed,
}

/// A connection as a god sees it.
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: Id,
    pub number: i32,
    pub host: Vec<u8>,
    pub name: Option<Name>,
    /// What it is in the middle of, in the word of the C++ server.
    pub stage: &'static str,
    /// Nothing if somebody plays: then their body has it.
    pub rank: Option<Rank>,
}

/// How far somebody is above others: 0 for whoever is no god.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rank {
    pub trust: i32,
    /// Only a god who is trusted with so much sees them.
    pub unseen_below: i32,
}

/// What somebody in the game reads or writes. As long as they do, their lines are no commands.
///
/// A text for a board is nowhere else, so whoever has one of these that is not wanted any more gives it
/// to [`Busy::ends`].
#[derive(Debug, Default)]
struct Busy {
    reading: Option<Pager>,
    writing: Option<Writing>,
}

/// Only a board draft and a notice still belong to their writer. A text in the
/// world can have several writers, and they all work on the same text.
#[derive(Debug)]
enum Writing {
    InWorld(Surface, usize),
    Board(Draft, Editor),
    Notice(Notice, Editor),
}

impl Busy {
    /// They write no more, whatever the reason: `end_text` in comm.c. They may have to be told
    /// something.
    fn ends(self, sessions: &mut Sessions, outside: &mut impl Outside) -> Option<Vec<u8>> {
        self.writing?.ends(sessions, outside)
    }
}

impl Writing {
    fn gone(&self, outside: &impl Outside) -> bool {
        matches!(self, Self::InWorld(on, _) if outside.current_text(on).is_none())
    }

    fn misses_news(&self, outside: &impl Outside) -> bool {
        match self {
            Self::InWorld(on, _) => on.misses_news() && !self.gone(outside),
            Self::Board(..) | Self::Notice(..) => true,
        }
    }

    fn next_line(&self, outside: &impl Outside) -> Option<usize> {
        match self {
            Self::InWorld(on, _) => outside.current_text(on).map(Editor::next_line_in),
            Self::Board(_, editor) | Self::Notice(_, editor) => Some(editor.next_line()),
        }
    }

    fn ends(self, sessions: &mut Sessions, outside: &mut impl Outside) -> Option<Vec<u8>> {
        match self {
            Self::InWorld(..) => None,
            Self::Board(draft, editor) => outside.posted(sessions, draft.ends(editor.into_text())),
            Self::Notice(notice, editor) => {
                outside.written(notice, editor.into_text());
                None
            }
        }
    }
}

#[derive(Debug)]
struct Session {
    host: Vec<u8>,
    /// The lowest that was free: `csocket`.
    number: i32,
    gmcp: gmcp::Terminal,
    stage: Stage,
}

/// For whoever watches from outside, such as a test: the stage without what is known in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum At {
    Name,
    Password,
    TakeOver,
    NewName,
    NewPassword,
    Retype,
    Race,
    Sex,
    Class,
    Behavior,
    Approval,
    News,
    Menu,
    Describing,
    ChangePassword,
    RetypeChange,
    Deleting,
    City,
    Playing,
    Refused,
}

/// Who may come in. The gods and the options of the server decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    /// Only gods come in, and there are no new characters: `wizlock`.
    pub locked: bool,
    pub newcomers: Newcomers,
    /// No character had a save when the server started. Whoever makes one then needs no approval,
    /// until the server starts again.
    pub nobody_yet: bool,
    /// Off with `--no-passwords`: a name is enough for a character that has a save. Nothing
    /// changes this while the server runs.
    pub passwords: bool,
    /// Keep the weekday hours chosen at startup with `-l`.
    pub lawful: bool,
}

/// `authorize all`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Newcomers {
    Welcome,
    /// A god lets each of them in.
    Asked,
    Refused,
}

/// From where somebody may not make a character: `ban`. A host that may not even connect does not
/// get as far as this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Open,
    NoNewcomers,
}

/// What is sent to a connection. [`Waiting`] keeps it until the pulse ends.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Sent {
    pub to: Id,
    /// Whether the client shows what is typed. These bytes go before any text.
    pub echo: Vec<u8>,
    pub then: Then,
}

/// What a connection reads at the end of the pulse, and whether it goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Reads(Vec<u8>),
    /// The login turns them away. They read all that still waits, and then this.
    TurnedAway(Vec<u8>),
    /// The connection ends for any other reason. Only this last word is read.
    Ends(Vec<u8>),
}

impl Sent {
    fn text(to: Id, text: impl Into<Vec<u8>>) -> Sent {
        Sent {
            to,
            echo: Vec::new(),
            then: Then::Reads(text.into()),
        }
    }

    fn end(to: Id, word: impl Into<Vec<u8>>) -> Sent {
        Sent {
            to,
            echo: Vec::new(),
            then: Then::Ends(word.into()),
        }
    }
}

/// All that one connection is sent in a pulse. After its end there is nobody to read any more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    at_once: Vec<u8>,
    /// The beginning of at_once that controls echo and is left out of stats.
    echo: usize,
    text: Option<Vec<u8>>,
    ended: bool,
}

impl Waiting {
    /// Queue the words and say whether the connection needs its last write now.
    /// A refusal includes earlier text. A last word replaces it. With no last
    /// word the ordinary close suffices.
    pub fn add(&mut self, sent: Sent) -> bool {
        let Some(waits) = self.open() else {
            return false;
        };
        waits.at_once.extend(sent.echo);
        waits.echo = waits.at_once.len();
        match sent.then {
            Then::Reads(text) => {
                waits.tell(&text);
                false
            }
            Then::TurnedAway(text) => {
                waits.tell(&text);
                waits.ended = true;
                true
            }
            Then::Ends(word) => {
                let says_goodbye = !word.is_empty();
                waits.at_once.extend(word);
                waits.end();
                says_goodbye
            }
        }
    }

    /// The world tells them something, too.
    pub fn tell(&mut self, text: &[u8]) {
        if let Some(waits) = self.open() {
            waits.text.get_or_insert_default().extend_from_slice(text);
        }
    }

    /// The connection is gone, and what waits is lost.
    pub fn end(&mut self) {
        if let Some(waits) = self.open() {
            waits.text = None;
            waits.ended = true;
        }
    }

    /// This, as long as it has not ended: nothing else changes it.
    fn open(&mut self) -> Option<&mut Waiting> {
        (!self.ended).then_some(self)
    }

    /// What goes to the client before the text.
    pub fn at_once(&self) -> &[u8] {
        &self.at_once
    }

    /// What waits, which may be an empty text. That is not the same as none: a prompt follows it.
    pub fn text(&self) -> Option<&[u8]> {
        self.text.as_deref()
    }

    pub fn has_ended(&self) -> bool {
        self.ended
    }

    /// How many bytes control echo, what goes first and the text that follows.
    pub(crate) fn take(&mut self) -> (usize, Vec<u8>, Option<Vec<u8>>) {
        (
            mem::take(&mut self.echo),
            mem::take(&mut self.at_once),
            self.text.take(),
        )
    }

    /// In bytes.
    pub(crate) fn len(&self) -> usize {
        self.at_once.len() + self.text.as_ref().map_or(0, Vec::len)
    }
}

/// What came of a line.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Heard<'a> {
    /// It was for the login, the menu, or a text that is read or written.
    Done(Vec<Sent>),
    /// It is a command for this body.
    Command(Name, &'a [u8]),
}

/// What a connection reads after everything else in a pulse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    Nothing,
    /// This one.
    Text(Vec<u8>),
    /// That of the game, for this body.
    Game(Name),
}

/// What a god says to somebody who waits to be let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict<'a> {
    Accepted,
    Refused,
    /// Something else, which changes nothing.
    Told(&'a [u8]),
}

/// Why a character cannot come into the world without its player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotLoad {
    IsInTheWorld,
    IsAtTheMenu,
}

/// Why a new name has not been confirmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRenamed<E> {
    /// Nobody can be called so: see [`Name::typed`].
    NotAName,
    /// They are not in the world.
    NotInTheWorld,
    /// Somebody has the new name: in a file, in the world, or while making a character.
    Taken,
    /// No file can have one of the names.
    NoFile,
    /// The old name must stay until an auction payment through its file can be checked.
    AwaitingPayment,
    /// What is kept under their name could not move. It is as it was.
    Files(E),
    /// Neither name is available until the files agree. No answer yet.
    Unsettled(E),
}

/// All connections, and what they are in the middle of.
///
/// Whether the server asks for passwords is said as it starts, and nobody changes it:
///
/// ```compile_fail,E0616
/// fn a_name_is_enough(sessions: &mut game::session::Sessions) {
///     sessions.door.passwords = false;
/// }
/// ```
pub struct Sessions {
    door: Door,
    names: names::Names,
    /// That the menu offers.
    story: Vec<u8>,
    next: u64,
    all: BTreeMap<Id, Session>,
    peak: usize,
    connected: Connected,
    /// The bodies whose link is lost.
    adrift: Adrift,
    addresses: Addresses,
}

impl Sessions {
    pub fn new(door: Door, story: Vec<u8>, addresses: Addresses) -> Sessions {
        Sessions {
            door,
            names: names::Names::default(),
            story,
            next: 0,
            all: BTreeMap::new(),
            peak: 0,
            connected: Connected::default(),
            adrift: Adrift::default(),
            addresses,
        }
    }

    /// At the start, read the address list and look up what it lacks in the saves.
    pub fn read_addresses(&mut self, file: &[u8], outside: &mut impl Outside) {
        self.addresses = Addresses::read(file, |name| outside.saved_standing(self, name));
        self.tells_of_addresses(outside);
    }

    /// Somebody new, who reads this greeting.
    pub fn connect(&mut self, host: Vec<u8>, greeting: &[u8]) -> Sent {
        let to = Id(self.next);
        self.next += 1;
        let is_free = |number: &i32| self.all.values().all(|one| one.number != *number);
        let session = Session {
            host,
            number: (FIRST_NUMBER..).find(is_free).unwrap_or(i32::MAX),
            gmcp: gmcp::Terminal::default(),
            stage: Stage::Name,
        };
        self.all.insert(to, session);
        Sent::text(
            to,
            [greeting, texts::WAIT.as_bytes(), texts::WHO.as_bytes()].concat(),
        )
    }

    /// Telnet state belongs to this connection, whichever character it plays.
    pub fn terminal(&mut self, id: Id) -> Option<&mut gmcp::Terminal> {
        Some(&mut self.all.get_mut(&id)?.gmcp)
    }

    /// Somebody has typed a line, which [`crate::commands::Typing`] gives. A connection that is
    /// gone says nothing any more.
    pub fn line<'a>(
        &mut self,
        id: Id,
        line: &'a [u8],
        site: Site,
        outside: &mut impl Outside,
    ) -> Heard<'a> {
        // It is not among the others while it is answered, and only an answer brings it back.
        let Some(session) = self.all.remove(&id) else {
            return Heard::Done(Vec::new());
        };
        let Session {
            host,
            number,
            gmcp,
            stage,
        } = session;
        let mut answer = login::Answer::new(id);
        let who = stage.loses();
        let was_playing = matches!(stage, Stage::Playing(..));
        let at_menu = stage.at_menu().map(|player| player.name().clone());
        let (stage, heard) = match stage {
            Stage::Playing(busy) => {
                let Some(body) = self.connected.body(id) else {
                    return Heard::Done(answer.finish(true));
                };
                let (busy, heard) = playing(body, busy, line, &mut answer, outside);
                (Some(Stage::Playing(busy)), heard)
            }
            stage => {
                let mut step = login::Step {
                    host: &host,
                    gmcp: gmcp.enabled(),
                    site,
                    sessions: self,
                    answer: &mut answer,
                    outside,
                };
                (step.line(stage, line), None)
            }
        };
        let closed = stage.is_none();
        if let Some(stage) = stage {
            let enters = !was_playing && matches!(stage, Stage::Playing(..));
            let session = Session {
                host,
                number,
                gmcp,
                stage,
            };
            self.all.insert(id, session);
            if enters {
                self.peak = self.peak.max(self.playing_count());
            }
        } else {
            if let Some(player) = at_menu {
                outside.left_the_menu(self, &player);
            }
            self.logs_who_is_lost(who, outside);
        }
        match heard {
            None => Heard::Done(answer.finish(closed)),
            Some(During::Command(body)) => Heard::Command(body, line),
            Some(During::Help(body, topic)) => {
                // A writer of a shared text can hear even their own error log.
                if let Some(help) = outside.writer_help(self, &body, &topic) {
                    let more = answer.help(help, outside.reader(&body));
                    if let Some(busy) = self.busy(id) {
                        busy.reading = more;
                    }
                }
                Heard::Done(answer.finish(closed))
            }
            Some(During::Finished(writing)) => {
                // end_text clears the pen before saving. A god who was writing can hear that save.
                if let Some(told) = writing.ends(self, outside) {
                    answer.say(told);
                }
                Heard::Done(answer.finish(closed))
            }
        }
    }

    /// The connection is gone: the client has closed it, or it did not read what it was sent. The
    /// body stays in the world.
    pub fn lost(&mut self, id: Id, outside: &mut impl Outside) {
        self.leave(id, false, outside);
    }

    /// A god closes the connection that controls this body, if there is one, with a last word. The
    /// body stays.
    #[must_use]
    pub fn turn_out(
        &mut self,
        body: &Name,
        word: &[u8],
        outside: &mut impl Outside,
    ) -> Option<Sent> {
        let to = self.controller(body)?;
        self.leave(to, false, outside);
        Some(Sent::end(to, word))
    }

    /// A connection ends, and if it has a seat, that is adrift.
    fn leave(&mut self, id: Id, taken_over: bool, outside: &mut impl Outside) {
        let Some(session) = self.all.remove(&id) else {
            return;
        };
        let who = session.stage.loses();
        if let Some(player) = session.stage.at_menu() {
            outside.left_the_menu(self, player.name());
        }
        match session.stage {
            Stage::Playing(busy) => {
                let seat = self.connected.release(id);
                // Nobody reads any more what there is to say of it.
                busy.ends(self, outside);
                if let Some(seat) = seat {
                    outside.lost_link(self, &seat, taken_over);
                    self.adrift.add(seat);
                }
            }
            _ => self.logs_who_is_lost(who, outside),
        }
    }

    /// A connection ends before anybody plays, or after they have left the game.
    fn logs_who_is_lost(&mut self, who: Option<(Name, i32)>, outside: &mut impl Outside) {
        let Some((name, unseen_below)) = who else {
            let nobody = "Losing descriptor without char.";
            return outside.logs(self, entry::Entry::of_the_file(nobody));
        };
        let line = [b"Losing player: ", name.as_bytes()].concat();
        let hidden = Gods::From(unseen_below);
        outside.logs(self, entry::Entry::new(Subject::Connections, hidden, &line));
    }

    /// Whoever is at the menu with this character reads this. None if nobody is.
    #[must_use]
    pub fn tells_at_the_menu(
        &self,
        player: &Name,
        text: impl FnOnce(Reader, Rank) -> Option<Vec<u8>>,
    ) -> Option<Sent> {
        let (to, stage, reader) = self.all.iter().find_map(|(id, session)| {
            let at_menu = session.stage.at_menu()?;
            (at_menu.name() == player).then(|| (*id, &session.stage, at_menu.account().reader))
        })?;
        Some(Sent::text(to, text(reader, stage.rank()?)?))
    }

    /// `load player` asks this before reading a file. Whoever is already here hears of
    /// the attempt even when their file cannot be read.
    pub fn may_load(&self, body: &Name) -> Result<(), CannotLoad> {
        let in_world = self.adrift.has(body) || self.connected.controller(body).is_some();
        rules::session::may_load(in_world, self.at_menu(body)).map_err(|refusal| match refusal {
            rules::session::LoadRefusal::IsInTheWorld => CannotLoad::IsInTheWorld,
            rules::session::LoadRefusal::IsAtTheMenu => CannotLoad::IsAtTheMenu,
        })
    }

    fn at_menu(&self, body: &Name) -> bool {
        self.all.values().any(|one| {
            one.stage
                .at_menu()
                .is_some_and(|player| player.name() == body)
        })
    }

    /// A god brings this character into the world without its player. Ask again now that
    /// there is a save. Only then make the one seat somebody can come back to.
    pub fn load(&mut self, body: Name) -> Result<Arrival, CannotLoad> {
        self.may_load(&body)?;
        Ok(self.adrift.load_adrift(body))
    }

    /// Check before paying auction debts and again when the name changes.
    pub(crate) fn proposed_name<E>(&self, body: &Name, new: &[u8]) -> Result<Name, NotRenamed<E>> {
        let new = Name::typed(new).ok_or(NotRenamed::NotAName)?.capital();
        let same = *body == new;
        let in_use = self.users(&new).next().is_some() || self.connected.controller(&new).is_some();
        let adrift = self.adrift.has(&new);
        if !rules::session::may_rename(same, in_use, adrift) {
            return Err(NotRenamed::Taken);
        }
        Ok(new)
    }

    /// A god gives the player of this body another name with `string char NAME name NEW`.
    /// The seat changes only after `moves` confirms the new name. A refusal keeps the old
    /// one. [`NotRenamed::Unsettled`] keeps both names out of use until recovery.
    /// A change of capitals alone moves no file.
    ///
    /// Use [`World::rename_player`](crate::world::live::World::rename_player), which does this too, and
    /// then [`Sessions::tells_of_addresses`].
    pub fn rename_seat<E>(
        &mut self,
        body: &Name,
        new: &[u8],
        moves: impl FnOnce(&Name, &Name) -> Result<(), NotRenamed<E>>,
    ) -> Result<NewName, NotRenamed<E>> {
        let new = self.proposed_name(body, new)?;
        let another = *body != new;
        let controller = self.controller(body);
        let mut seat = match controller {
            Some(id) => self.connected.release(id),
            None => self.adrift.take_for_rename(body),
        }
        .ok_or(NotRenamed::NotInTheWorld)?;
        let moved = if another { moves(body, &new) } else { Ok(()) };
        let name = moved.map(|()| seat.renamed(new));
        // On refusal the seat still has the old name. The connection is free and the
        // proposed name was checked above. The file move has no access to the sessions.
        match controller {
            Some(id) => self
                .connected
                .attach(id, seat)
                .map_err(|_| NotRenamed::Taken)?,
            None => self.adrift.add(seat),
        }
        if let Ok(name) = &name {
            self.addresses.renamed(name.old(), name.new_name());
        }
        name
    }

    /// Somebody has entered the game from this address. Their connection is not among the others, and they read of
    /// it too if they are a god: so whoever sends them their answer then asks for [`Sessions::tells_of_addresses`].
    fn has_entered(&mut self, player: &Name, host: &[u8], outside: &mut impl Outside) {
        let there = self.all.iter().filter(|(_, session)| session.host == host);
        let mut others: Vec<Name> = there
            .filter_map(|(&id, _)| self.body_of(id).cloned())
            .collect();
        outside.newest_first(&mut others);
        self.addresses.comes(player, &others, outside);
    }

    /// The log says how the list of those who come from the same address has changed.
    pub fn tells_of_addresses(&mut self, outside: &mut impl Outside) {
        for line in self.addresses.said() {
            outside.logs(self, entry::Entry::new(Subject::Errors, Gods::All, &line));
        }
    }

    /// Somebody in the game was saved, and `find` says this of them from now on.
    pub fn was_saved(&mut self, player: &Name, standing: Standing) {
        self.addresses.is_now(player, standing);
    }

    /// The save of a player is gone for good, by a god or because they wanted it so. If they have a body,
    /// nobody controls it, and it leaves the world with this.
    pub fn was_deleted(&mut self, player: &Name, outside: &mut impl Outside) {
        self.adrift.gone(player);
        self.addresses.deleted(player);
        self.tells_of_addresses(outside);
    }

    /// The command `find`, with what follows it, and what its god reads.
    pub fn find(&mut self, line: &[u8], colors: bool, outside: &mut impl Outside) -> Vec<u8> {
        let there = self.bodies().into_iter().map(|(body, _)| body.clone());
        let there: Vec<Name> = there.collect();
        // Looking up a save can speak to those playing, but does not use this list.
        let mut addresses = mem::take(&mut self.addresses);
        let mut text = Vec::new();
        // Each cprintf in trackchar.c ends its own colors, even the one between two pieces of a line.
        addresses.find(line, &there, self, outside, |piece| {
            text.extend(colored(piece, colors));
        });
        self.addresses = addresses;
        self.tells_of_addresses(outside);
        text
    }

    /// `trackchar.list` as it is to be written, if something is not in it.
    pub fn unsaved_addresses(&self) -> Option<Unsaved> {
        self.addresses.unsaved()
    }

    /// This is in the file now.
    pub fn addresses_were_saved(&mut self, file: Unsaved) {
        self.addresses.were_saved(file);
    }

    /// The connections that are using this name, the newest first.
    fn users(&self, name: &Name) -> impl Iterator<Item = Id> {
        self.all.iter().rev().filter_map(move |(&id, session)| {
            (self.name(id, &session.stage) == Some(name)).then_some(id)
        })
    }

    fn name<'a>(&'a self, id: Id, stage: &'a Stage) -> Option<&'a Name> {
        match stage {
            Stage::Playing(_) => self.body_of(id),
            _ => stage.login_name(),
        }
    }

    /// The body has left the world. Take its one seat, wherever it was.
    fn finished(&mut self, body: &Name) -> Option<(Id, Session, Returned)> {
        if self.adrift.gone(body) {
            return None;
        }
        let to = self.controller(body)?;
        Some((
            to,
            self.all.remove(&to)?,
            self.connected.return_to_menu(to)?,
        ))
    }

    /// The player is already saved and gone. The connection ends without a menu.
    #[must_use]
    pub fn purged(&mut self, body: &Name, outside: &mut impl Outside) -> Option<Sent> {
        let (to, session, _) = self.finished(body)?;
        let Stage::Playing(busy) = session.stage else {
            return None;
        };
        busy.ends(self, outside);
        Some(Sent::end(to, ""))
    }

    /// Whoever quits, rents a room or dies is at the menu again, with the character as it is now.
    #[must_use]
    pub fn left_the_world(&mut self, account: Account, outside: &mut impl Outside) -> Option<Sent> {
        let (to, session, seat) = self.finished(&account.name)?;
        let Stage::Playing(busy) = session.stage else {
            return None;
        };
        let mut text = busy.ends(self, outside).unwrap_or_default();
        text.extend(MENU.bytes());
        let stage = Stage::Menu(seat.left(account));
        self.all.insert(to, Session { stage, ..session });
        Some(Sent::text(to, text))
    }

    /// Whoever controls this body reads a long text. This is the first page.
    #[must_use]
    pub fn read(&mut self, body: &Name, text: Vec<u8>, reader: Reader) -> Option<Sent> {
        let to = self.controller(body)?;
        let (text, more) = Pager::show(text, reader);
        let busy = self.busy(to)?;
        // Whoever reads everything at once still has the pages of a text from before.
        if reader.pages {
            busy.reading = more;
        }
        Some(Sent::text(to, text))
    }

    /// Each line is on this text at once. There is no copy waiting to go back at the end.
    #[must_use]
    pub fn write(
        &mut self,
        body: &Name,
        on: Surface,
        most: usize,
        outside: &mut impl Outside,
    ) -> Option<Sent> {
        outside.current_text(&on)?;
        self.begin(body, Writing::InWorld(on, most), outside)
    }

    /// One field of one room, as long as that field and the right to it stay.
    #[must_use]
    pub fn write_in_room(
        &mut self,
        body: &Name,
        target: RoomText,
        outside: &mut impl Outside,
    ) -> Option<Sent> {
        let most = target.most();
        self.write(body, Surface::room(target), most, outside)
    }

    /// The room, an exit, or a particular text went away. Everybody
    /// writing there is told once. What they type next is a command.
    #[must_use]
    pub fn stop_room_writing(&mut self, gone: &Replaced) -> Vec<Sent> {
        let mut told = Vec::new();
        for (id, session) in self.all.iter_mut().rev() {
            if let Stage::Playing(busy) = &mut session.stage {
                let ended = busy.writing.take_if(
                    |writing| matches!(writing, Writing::InWorld(on, _) if on.ends_with(gone)),
                );
                if ended.is_some() {
                    told.push(Sent::text(*id, texts::NOTHING_TO_WRITE_ON));
                }
            }
        }
        told
    }

    /// Whoever controls this body writes a message for a board from now on. Only one can write on a
    /// board at a time, so if somebody does already, the draft comes back.
    pub fn write_on_board(
        &mut self,
        body: &Name,
        draft: Draft,
        outside: &mut impl Outside,
    ) -> Result<Option<Sent>, Draft> {
        if self.writes_on(draft.board()) {
            return Err(draft);
        }
        let editor = Editor::new(Vec::new(), LONGEST_TEXT);
        Ok(self.begin(body, Writing::Board(draft, editor), outside))
    }

    /// Whoever controls this body writes one of the texts for everybody from now on. No other god may
    /// write one.
    #[must_use]
    pub fn write_notice(
        &mut self,
        body: &Name,
        notice: Notice,
        outside: &mut impl Outside,
    ) -> Option<Sent> {
        let editor = Editor::new(Vec::new(), LONGEST_TEXT);
        self.begin(body, Writing::Notice(notice, editor), outside)
    }

    /// Whether anybody has such a text that has not ended.
    pub fn writes_a_notice(&self) -> bool {
        self.writes(|on| matches!(on, Writing::Notice(..)))
    }

    /// If they are writing something else, because somebody has made them do this, that ends.
    fn begin(&mut self, body: &Name, writing: Writing, outside: &mut impl Outside) -> Option<Sent> {
        let to = self.controller(body)?;
        let last = self.busy(to)?.writing.take();
        let told = last.and_then(|last| last.ends(self, outside));
        self.busy(to)?.writing = Some(writing);
        told.map(|told| Sent::text(to, told))
    }

    /// Whether anybody has a text for this board that has not ended.
    pub fn writes_on(&self, board: BoardNumber) -> bool {
        self.writes(|on| matches!(on, Writing::Board(is, _) if is.board() == board))
    }

    fn writes(&self, is_it: impl Fn(&Writing) -> bool) -> bool {
        self.all.values().any(|session| match &session.stage {
            Stage::Playing(busy) => busy.writing.as_ref().is_some_and(&is_it),
            _ => false,
        })
    }

    /// `stop_writing_in`. Keep any page they are reading. The next line is no
    /// longer for the vanished field, even when it came in the same pulse.
    #[must_use]
    pub fn nothing_left(&mut self, to: Id, outside: &impl Outside) -> Option<Sent> {
        self.busy(to)?
            .writing
            .take_if(|writing| writing.gone(outside))?;
        Some(Sent::text(to, texts::NOTHING_TO_WRITE_ON))
    }

    /// Whether the writer misses what others are told: `IS_WRITING`.
    pub fn is_writing(&self, body: &Name, outside: &impl Outside) -> bool {
        let Some(session) = self.controller(body).and_then(|id| self.all.get(&id)) else {
            return false;
        };
        matches!(&session.stage, Stage::Playing(busy)
            if busy.writing.as_ref().is_some_and(|writing| writing.misses_news(outside)))
    }

    /// They have not typed anything for so long that they are pulled into the void. If they write on a
    /// board, that ends, so that others can.
    #[must_use]
    pub fn leaves_the_board(&mut self, body: &Name, outside: &mut impl Outside) -> Option<Sent> {
        let to = self.controller(body)?;
        let writing = &mut self.busy(to)?.writing;
        let writing = writing.take_if(|writing| matches!(writing, Writing::Board(..)))?;
        let mut told = texts::OTHERS_NEED_THE_PEN.as_bytes().to_vec();
        told.extend(writing.ends(self, outside).unwrap_or_default());
        Some(Sent::text(to, told))
    }

    fn busy(&mut self, id: Id) -> Option<&mut Busy> {
        match &mut self.all.get_mut(&id)?.stage {
            Stage::Playing(busy) => Some(busy),
            _ => None,
        }
    }

    pub fn door(&self) -> Door {
        self.door
    }

    /// `wizlock`, which is for the world to refuse to anybody but a god.
    pub fn lock(&mut self, locked: bool) {
        self.door.locked = locked;
    }

    /// `authorize all`, which is for the world to refuse to anybody but a god. Those who wait
    /// already are let in or turned away with it.
    #[must_use]
    pub fn authorize_all(&mut self, newcomers: Newcomers) -> Vec<Sent> {
        self.door.newcomers = newcomers;
        match newcomers {
            Newcomers::Welcome => self.tell_waiting(None, Verdict::Accepted),
            Newcomers::Refused => self.tell_waiting(None, Verdict::Refused),
            Newcomers::Asked => Vec::new(),
        }
    }

    /// `authorize` with a name: a god has decided about somebody who waits to be let in.
    #[must_use]
    pub fn authorize(&mut self, name: &Name, verdict: Verdict<'_>) -> Option<Sent> {
        self.tell_waiting(Some(name), verdict).pop()
    }

    /// The newest of this name, or all.
    fn tell_waiting(&mut self, name: Option<&Name>, verdict: Verdict<'_>) -> Vec<Sent> {
        let mut sent = Vec::new();
        for (id, session) in self.all.iter_mut().rev() {
            let Stage::Approval(newcomer, asked) = &mut session.stage else {
                continue;
            };
            if name.is_some_and(|name| *name != newcomer.name) {
                continue;
            }
            let text: &[u8] = match verdict {
                Verdict::Accepted => {
                    *asked = Asked::Accepted;
                    b"You have been accepted.  Press enter"
                }
                Verdict::Refused => {
                    *asked = Asked::Refused;
                    b"You have been denied.  Press enter"
                }
                Verdict::Told(text) => text,
            };
            sent.push(Sent::text(*id, [text, b"\n\r"].concat()));
            if name.is_some() {
                break;
            }
        }
        sent
    }

    fn playing_count(&self) -> usize {
        self.all.keys().filter_map(|&id| self.body_of(id)).count()
    }

    /// Most and current players, excluding the menu and bodies that have lost their link.
    pub(crate) fn attendance(&self) -> (usize, usize) {
        (self.peak, self.playing_count())
    }

    /// All connections, the newest first.
    pub fn all(&self) -> impl Iterator<Item = Seen> {
        self.all.iter().rev().map(|(id, session)| Seen {
            id: *id,
            number: session.number,
            host: session.host.clone(),
            name: self.name(*id, &session.stage).cloned(),
            stage: session.stage.word(),
            rank: session.stage.rank(),
        })
    }

    /// A god closes a connection. If somebody plays there, the body stays.
    pub fn close(&mut self, id: Id, outside: &mut impl Outside) -> Sent {
        self.leave(id, false, outside);
        Sent::end(id, "")
    }

    /// Who waits to be let in, and from where.
    pub fn waiting(&self) -> impl Iterator<Item = (&Name, &[u8])> {
        self.all
            .values()
            .rev()
            .filter_map(|session| match &session.stage {
                Stage::Approval(newcomer, _) => Some((&newcomer.name, &session.host[..])),
                _ => None,
            })
    }

    /// During entry the name is already reserved against a second load. The connection
    /// is visible to the rest of the game only once the world has answered.
    pub fn controller(&self, body: &Name) -> Option<Id> {
        self.connected
            .controller(body)
            .filter(|id| self.all.contains_key(id))
    }

    /// The bodies in the world, each with the connection that controls it.
    pub fn bodies(&self) -> Vec<(&Name, Option<Id>)> {
        let played = self
            .all
            .keys()
            .filter_map(|&id| self.body_of(id).map(|name| (name, Some(id))));
        let adrift = self.adrift.bodies().map(|body| (body, None));
        played.chain(adrift).collect()
    }

    /// The body that a connection controls.
    pub fn body_of(&self, id: Id) -> Option<&Name> {
        self.all.get(&id)?;
        self.connected.body(id)
    }

    /// What the connection is in the middle of, or nothing if it is gone.
    pub fn at(&self, id: Id) -> Option<At> {
        self.all.get(&id).map(|session| session.stage.at())
    }

    /// All that a connection is sent in a pulse, as it goes to the client: in the game with a new
    /// line before it, unless the player has typed one in this pulse, and with one after it.
    pub fn framed(
        &self,
        id: Id,
        typed: bool,
        text: Vec<u8>,
        outside: &mut impl Outside,
    ) -> Vec<u8> {
        let Some(body) = self.body_of(id) else {
            return text;
        };
        let line = |wanted| if wanted { &b"\n\r"[..] } else { b"" };
        let compact = outside.reader(body).compact;
        [line(!typed), &text, line(!compact)].concat()
    }

    /// What the connection reads at the end of a pulse in which it was sent something or typed a
    /// line.
    pub fn prompt(&self, id: Id, outside: &impl Outside) -> Prompt {
        let number = match self.all.get(&id).map(|session| &session.stage) {
            Some(Stage::Playing(busy)) => match (&busy.reading, &busy.writing) {
                (Some(_), _) => return Prompt::Text(MORE.into()),
                (None, Some(writing)) => writing.next_line(outside),
                (None, None) => {
                    return self
                        .body_of(id)
                        .cloned()
                        .map_or(Prompt::Nothing, Prompt::Game);
                }
            },
            Some(Stage::Describing(_, editor, None)) => Some(editor.next_line()),
            _ => None,
        };
        match number {
            Some(line) => Prompt::Text(format!("{line:02}] ").into_bytes()),
            None => Prompt::Nothing,
        }
    }
}

/// What a line of somebody in the game was for, if not for what they read.
enum During {
    Command(Name),
    Help(Name, Vec<u8>),
    Finished(Writing),
}

fn playing(
    body: &Name,
    mut busy: Busy,
    line: &[u8],
    answer: &mut login::Answer,
    outside: &mut impl Outside,
) -> (Busy, Option<During>) {
    let reader = outside.reader(body);
    if let Some(pager) = busy.reading {
        busy.reading = pager.line(line, reader, answer);
        return (busy, None);
    }
    let body = body.clone();
    let Some(mut writing) = busy.writing.take() else {
        return (busy, Some(During::Command(body)));
    };
    let written = match &mut writing {
        Writing::InWorld(on, most) => {
            let Some(text) = outside.current_text(on) else {
                answer.say(texts::NOTHING_TO_WRITE_ON);
                return (busy, None);
            };
            let empty = text.is_empty();
            let mut editor = Editor::new(text.to_vec(), *most);
            let edited = editor.line(line);
            // Viewing an unwritten field leaves it unwritten. @ and deleting
            // the last line both leave a real, empty string.
            let writes = !empty || !editor.text().is_empty() || matches!(edited, Edited::Done(_));
            if on.keeps_line(writes) && !outside.keeps_text(&body, on, editor.into_text()) {
                answer.say(texts::NOTHING_TO_WRITE_ON);
                return (busy, None);
            }
            login::edited(edited, reader, answer)
        }
        Writing::Board(_, editor) | Writing::Notice(_, editor) => {
            login::write(editor, None, line, reader, answer)
        }
    };
    match written {
        Written::On(reading) => {
            busy.reading = reading;
            busy.writing = Some(writing);
            (busy, None)
        }
        Written::Help(topic) => {
            busy.writing = Some(writing);
            (busy, Some(During::Help(body, topic)))
        }
        Written::Ends => (busy, Some(During::Finished(writing))),
    }
}

impl Stage {
    fn at(&self) -> At {
        match self {
            Stage::Name => At::Name,
            Stage::Password { .. } => At::Password,
            Stage::TakeOver(_) => At::TakeOver,
            Stage::NewName(_) => At::NewName,
            Stage::NewPassword(_) => At::NewPassword,
            Stage::Retype(_) => At::Retype,
            Stage::Race(_) => At::Race,
            Stage::Sex(_) => At::Sex,
            Stage::Class(_) => At::Class,
            Stage::Behavior(_) => At::Behavior,
            Stage::Approval(..) => At::Approval,
            Stage::News(_) => At::News,
            Stage::Menu(_) => At::Menu,
            Stage::Describing(..) => At::Describing,
            Stage::ChangePassword(_) => At::ChangePassword,
            Stage::RetypeChange(..) => At::RetypeChange,
            Stage::Deleting(_) => At::Deleting,
            Stage::City(_) => At::City,
            Stage::Playing(..) => At::Playing,
            Stage::Refused(..) => At::Refused,
        }
    }

    /// What the C++ server calls it, in `do_users`.
    fn word(&self) -> &'static str {
        match self {
            Stage::Name | Stage::NewName(_) => "Q_NAME",
            Stage::Password { .. } | Stage::NewPassword(_) | Stage::Retype(_) => "Q_PASS",
            Stage::TakeOver(_) | Stage::Deleting(_) => "UPDATE",
            Stage::Race(_) => "Q_RACE",
            Stage::Sex(_) => "Q_SEX",
            Stage::Class(_) => "Q_CLASS",
            Stage::Behavior(_) => "Q_ALIGN",
            Stage::Approval(..) => "AWT_AUTH",
            Stage::News(_) => "MOTD",
            Stage::Menu(_) => "MENU",
            Stage::Describing(..) => "DSCR",
            Stage::ChangePassword(_) | Stage::RetypeChange(..) => "PASS_CHNGE",
            Stage::City(_) => "SLCT_CITY",
            Stage::Playing(..) => "PLAYING",
            Stage::Refused(_, Refusal::Locked(_)) => "WIZLCK_MSG",
            Stage::Refused(_, Refusal::Closed) => "CLOSE",
        }
    }

    /// That of somebody who does not play, by their save. Whoever is new is no god.
    fn rank(&self) -> Option<Rank> {
        let account = match self {
            Stage::Playing(..) => return None,
            Stage::Password { account, .. } | Stage::TakeOver(Some(account)) => account,
            Stage::News(player)
            | Stage::Menu(player)
            | Stage::Describing(player, ..)
            | Stage::ChangePassword(player)
            | Stage::RetypeChange(player, _)
            | Stage::Deleting(player)
            | Stage::City(player) => player.account(),
            _ => return Some(Rank::default()),
        };
        Some(Rank {
            trust: account.trust,
            unseen_below: account.unseen_below,
        })
    }

    /// Which name they use before playing. A player in the game has a connected seat instead.
    fn login_name(&self) -> Option<&Name> {
        match self {
            Stage::Name | Stage::TakeOver(None) | Stage::Playing(_) => None,
            Stage::NewName(name) | Stage::NewPassword(name) => Some(name),
            Stage::Retype(who) => Some(&who.name),
            Stage::Race(rolled) => Some(&rolled.who.name),
            Stage::Sex(raced) => Some(&raced.rolled.who.name),
            Stage::Class(sized) => Some(&sized.raced.rolled.who.name),
            Stage::Behavior(classed) => Some(&classed.sized.raced.rolled.who.name),
            Stage::Approval(newcomer, _) => Some(&newcomer.name),
            Stage::Password { account, .. } | Stage::TakeOver(Some(account)) => Some(&account.name),
            Stage::News(_)
            | Stage::Menu(_)
            | Stage::Describing(..)
            | Stage::ChangePassword(_)
            | Stage::RetypeChange(..)
            | Stage::Deleting(_)
            | Stage::City(_) => self.at_menu().map(Player::name),
            Stage::Refused(name, _) => name.as_ref(),
        }
    }

    /// Who is let in, with a character that is not in the world.
    fn at_menu(&self) -> Option<&Player> {
        match self {
            Stage::News(player)
            | Stage::Menu(player)
            | Stage::Describing(player, ..)
            | Stage::ChangePassword(player)
            | Stage::RetypeChange(player, _)
            | Stage::Deleting(player)
            | Stage::City(player) => Some(player),
            _ => None,
        }
    }

    /// Whom the log names if the connection ends now, and from which trust on gods see them.
    fn loses(&self) -> Option<(Name, i32)> {
        let unseen_below = self.rank().map_or(0, |rank| rank.unseen_below);
        Some((self.login_name()?.clone(), unseen_below))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::commands::{Typed, Typing};

    /// Whoever is gone reads nothing more, whatever is sent to them, and nothing of it waits.
    #[kani::proof]
    #[kani::unwind(3)]
    fn nothing_waits_after_the_end() {
        let ended = Waiting {
            at_once: vec![kani::any()],
            echo: usize::from(kani::any::<bool>()),
            text: kani::any::<bool>().then(|| vec![kani::any()]),
            ended: true,
        };
        let mut waits = ended.clone();
        let text = vec![kani::any()];
        let comes: u8 = kani::any_where(|comes| *comes < 5);
        let then = match comes {
            0 => Then::Reads(text.clone()),
            1 => Then::TurnedAway(text.clone()),
            _ => Then::Ends(text.clone()),
        };
        match comes {
            3 => waits.tell(&text),
            4 => waits.end(),
            _ => assert!(!waits.add(Sent {
                to: Id(1),
                echo: text,
                then,
            })),
        }
        assert!(waits == ended);
        kani::cover!(comes == 1, "turned away");
        kani::cover!(comes == 3 && ended.text.is_some(), "more of a text");
        kani::cover!(comes == 4 && ended.text.is_some(), "a second end");
    }

    /// A page, an optional notice from the room and a second page, one byte each.
    /// No prompt or further turn can overtake any of their unsent bytes.
    #[kani::proof]
    #[kani::unwind(4)]
    fn a_page_turn_waits_for_the_last_byte() {
        let (first, notice, second, prompt): (u8, u8, u8, u8) = kani::any();
        // Keep the length and cut constant at each call so the verifier can
        // discard the unused branches of the buffer operations.
        let cut: u8 = kani::any();
        let pages = [first, second];
        let heard = [first, notice, second];
        match cut {
            0 => read_pages(pages, 0, prompt),
            1 => read_pages(pages, 1, prompt),
            2 => read_pages(heard, 0, prompt),
            3 => read_pages(heard, 1, prompt),
            _ => read_pages(heard, 2, prompt),
        }
        kani::cover!(cut == 0 && first != second, "only the pages wait");
        kani::cover!(cut == 1, "just the first page read");
        kani::cover!(cut == 2, "all three bytes wait");
        kani::cover!(cut == 3 && first != notice, "a word between pages");
        kani::cover!(cut == 4, "only the second page waits");
    }

    fn read_pages<const N: usize>(ordered: [u8; N], read: usize, prompt: u8) {
        let mut client = crate::client::Client::new();
        let Some(Typed::Line(turn)) = Typing::default().receive(b"\n").pop() else {
            panic!("Return was lost");
        };
        assert!(client.typed(turn).is_ok());
        assert!(!client.add(Sent::text(Id(1), [ordered[0]])));
        if N == 3 {
            client.tell(&ordered[1..2]);
        }
        // What waits in the game still lets the reader turn the page.
        let turn = client.turn().expect("lost input");
        assert!(turn.is_empty());
        assert!(!client.add(Sent::text(Id(1), [ordered[N - 1]])));
        assert!(client.send(std::convert::identity));
        assert!(client.unread() == ordered);

        // At every short write, no prompt can overtake the remaining text.
        assert!(client.took(read) == read);
        assert!(client.typed(turn).is_ok());
        assert!(client.turn().is_none());
        client.show(&[prompt]);
        assert!(client.unread() == &ordered[read..]);
        let rest = ordered.len() - read;
        assert!(client.took(rest) == rest);
        assert!(!client.is_behind());
        assert!(!client.send(std::convert::identity));
        client.show(&[prompt]);
        assert!(client.unread() == [prompt]);
        assert!(client.turn().is_none());
        assert!(client.took(1) == 1);
        assert!(client.turn().is_some_and(|line| line.is_empty()));
    }
}
