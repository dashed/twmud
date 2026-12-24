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
//! For each player's body in the world there is one [`Seat`], and nobody but this module can make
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
//! another player reads (`snoop`). Two more are not here, and are off in the C++ server as it is
//! run: asking a client who its user is (`ident.c`), and the option `-l`, which turns players away
//! in working hours (`TimeCheck` in `interpreter.c`). What the C++ server tells its gods and logs
//! about logins comes with the log.

mod color;
mod editor;
mod login;
mod making;
mod outside;
mod pager;
mod password;
mod texts;

use std::collections::BTreeMap;

pub use color::colored;
pub use editor::{Edited, Editor};
pub use making::{CLASSES, Choice, Classes, Needs, RACES, Race, Scores, Size};
pub use outside::{
    Account, Back, Change, Entry, Help, Load, Name, Newcomer, Outside, Reader, Room, Unreadable,
};
pub use pager::Pager;
pub use password::{Hash, Password, Salt};

use crate::random::Random;
use login::{Asked, Named, Rolled, Sized, WithClass, WithRace, Written};
use texts::{MENU, MORE};

/// A connection. The number of one that is gone is not used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u64);

/// The right to control one body in the world. There is one for each, and it cannot be copied.
#[derive(Debug)]
#[must_use = "a body without its seat can never be controlled again"]
struct Seat {
    body: Name,
}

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
    News(Account),
    Menu(Account),
    /// They write a text about themselves. Until it is saved the old one stays there.
    Describing(Account, Editor, Option<Pager>),
    ChangePassword(Account),
    RetypeChange(Account, Hash),
    Deleting(Account),
    City(Account),
    Playing(Seat, Busy),
    /// They have read why they cannot come in. The next line, whatever it is, ends it. Until then
    /// their name is in use.
    Refused(Option<Name>),
}

/// What somebody in the game reads or writes. As long as they do, their lines are no commands.
#[derive(Debug, Default)]
struct Busy {
    reading: Option<Pager>,
    writing: Option<Editor>,
}

#[derive(Debug)]
struct Session {
    host: Vec<u8>,
    /// A new character's first message of the day has colors if the client speaks GMCP.
    gmcp: bool,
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

/// The texts that the server reads as it starts.
#[derive(Clone, Debug, Default)]
pub struct News {
    /// The message of the day.
    pub today: Vec<u8>,
    /// That of the gods.
    pub for_gods: Vec<u8>,
    pub story: Vec<u8>,
}

/// What is sent to a connection, and whether that was the last of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub to: Id,
    /// Whether the client shows what is typed. This goes to it at once, before any text that still
    /// waits.
    pub echo: Vec<u8>,
    pub text: Vec<u8>,
    /// The connection is closed after the text.
    pub closed: bool,
}

impl Sent {
    fn text(to: Id, text: impl Into<Vec<u8>>) -> Sent {
        Sent {
            to,
            echo: Vec::new(),
            text: text.into(),
            closed: false,
        }
    }

    fn end(to: Id, text: impl Into<Vec<u8>>) -> Sent {
        Sent {
            closed: true,
            ..Sent::text(to, text)
        }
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
    /// It was a line of a text that somebody in the game writes: this is the text so far, and
    /// whether that was the end of it.
    Written {
        body: Name,
        text: Vec<u8>,
        ends: bool,
        sent: Vec<Sent>,
    },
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

pub struct Sessions {
    door: Door,
    news: News,
    next: u64,
    all: BTreeMap<Id, Session>,
    /// The bodies whose link is lost.
    adrift: BTreeMap<Name, Seat>,
}

impl Sessions {
    pub fn new(door: Door, news: News) -> Sessions {
        Sessions {
            door,
            news,
            next: 0,
            all: BTreeMap::new(),
            adrift: BTreeMap::new(),
        }
    }

    /// Somebody new, who reads this greeting.
    pub fn connect(&mut self, host: Vec<u8>, greeting: &[u8]) -> Sent {
        let to = Id(self.next);
        self.next += 1;
        let session = Session {
            host,
            gmcp: false,
            stage: Stage::Name,
        };
        self.all.insert(to, session);
        Sent::text(
            to,
            [greeting, texts::WAIT.as_bytes(), texts::WHO.as_bytes()].concat(),
        )
    }

    /// The client of this connection has said that it speaks GMCP.
    pub fn speaks_gmcp(&mut self, id: Id) {
        if let Some(session) = self.all.get_mut(&id) {
            session.gmcp = true;
        }
    }

    /// Somebody has typed a line, which [`crate::commands::Typing`] gives. A connection that is
    /// gone says nothing any more.
    pub fn line<'a>(
        &mut self,
        id: Id,
        line: &'a [u8],
        site: Site,
        outside: &mut impl Outside,
        random: &mut impl Random,
    ) -> Heard<'a> {
        // It is not among the others while it is answered, and only an answer brings it back.
        let Some(session) = self.all.remove(&id) else {
            return Heard::Done(Vec::new());
        };
        let Session { host, gmcp, stage } = session;
        let mut answer = login::Answer::new(id);
        let (stage, heard) = match stage {
            Stage::Playing(seat, busy) => {
                let (busy, heard) = playing(&seat, busy, line, &mut answer, outside);
                (Some(Stage::Playing(seat, busy)), heard)
            }
            stage => {
                let mut step = login::Step {
                    host: &host,
                    gmcp,
                    site,
                    sessions: self,
                    answer: &mut answer,
                    outside,
                    random,
                };
                (step.line(stage, line), None)
            }
        };
        let closed = stage.is_none();
        if let Some(stage) = stage {
            self.all.insert(id, Session { host, gmcp, stage });
        }
        let sent = answer.finish(closed);
        match heard {
            None => Heard::Done(sent),
            Some(During::Command(body)) => Heard::Command(body, line),
            Some(During::Writing { body, text, ends }) => Heard::Written {
                body,
                text,
                ends,
                sent,
            },
        }
    }

    /// The connection is gone: the client has closed it, or it did not read what it was sent. The
    /// body stays in the world.
    pub fn lost(&mut self, id: Id, outside: &mut impl Outside) {
        self.leave(id, false, outside);
    }

    /// A god closes the connection that controls this body, if there is one, with a last word. The
    /// body stays.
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
        if let Stage::Playing(seat, _) = session.stage {
            outside.lost_link(&seat.body, taken_over);
            self.adrift.insert(seat.body.clone(), seat);
        }
    }

    /// The seat of a body that comes into the world. No other has this name: whoever is at the
    /// menu with it is the only one, because all others are asked for the password first, and
    /// close this one when they give it.
    fn new_seat(&mut self, body: Name) -> Seat {
        debug_assert!(self.bodies().iter().all(|(other, _)| **other != body));
        Seat { body }
    }

    /// Whether a god may bring this character into the world, without its player: `load player`.
    /// If so, it is in the world from now on, and nobody controls it.
    pub fn load(&mut self, body: Name) -> Result<(), CannotLoad> {
        if self.bodies().iter().any(|(other, _)| **other == body) {
            return Err(CannotLoad::IsInTheWorld);
        }
        let mut users = self.all.values().map(|session| &session.stage);
        if users.any(|stage| stage.is_at_menu() && stage.name() == Some(&body)) {
            return Err(CannotLoad::IsAtTheMenu);
        }
        let seat = self.new_seat(body.clone());
        self.adrift.insert(body, seat);
        Ok(())
    }

    /// The connections that are using this name, the newest first.
    fn users(&self, name: &Name) -> impl Iterator<Item = Id> {
        let all = self.all.iter().rev();
        all.filter(move |(_, session)| session.stage.name() == Some(name))
            .map(|(id, _)| *id)
    }

    /// A body has left the world: its player has quit, rented a room or died, or a god has taken it
    /// out. Whoever controls it is at the menu again, with the character as it is now, but in no
    /// room.
    pub fn left_the_world(&mut self, account: Account) -> Option<Sent> {
        if self.adrift.remove(&account.name).is_some() {
            return None;
        }
        let to = self.controller(&account.name)?;
        let session = self.all.get_mut(&to)?;
        // Wherever they were: the time at the menu heals nothing.
        let room = Room::NOWHERE;
        session.stage = Stage::Menu(Account { room, ..account });
        Some(Sent::text(to, MENU))
    }

    /// Whoever controls this body reads a long text. This is the first page.
    pub fn read(&mut self, body: &Name, text: Vec<u8>, reader: Reader) -> Option<Sent> {
        let to = self.controller(body)?;
        let (text, more) = Pager::show(text, reader);
        self.busy(to)?.reading = more;
        Some(Sent::text(to, text))
    }

    /// Whoever controls this body goes on with this text, of at most so many bytes.
    pub fn write(&mut self, body: &Name, text: Vec<u8>, most: usize) {
        let busy = self.controller(body).and_then(|id| self.busy(id));
        if let Some(busy) = busy {
            busy.writing = Some(Editor::new(text, most));
        }
    }

    /// What they write on is gone, and they are told, if they were writing.
    pub fn stop_writing(&mut self, body: &Name) -> Option<Sent> {
        let to = self.controller(body)?;
        self.busy(to)?.writing.take()?;
        Some(Sent::text(to, texts::NOTHING_TO_WRITE_ON))
    }

    fn busy(&mut self, id: Id) -> Option<&mut Busy> {
        match &mut self.all.get_mut(&id)?.stage {
            Stage::Playing(_, busy) => Some(busy),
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
    pub fn authorize_all(&mut self, newcomers: Newcomers) -> Vec<Sent> {
        self.door.newcomers = newcomers;
        match newcomers {
            Newcomers::Welcome => self.tell_waiting(None, Verdict::Accepted),
            Newcomers::Refused => self.tell_waiting(None, Verdict::Refused),
            Newcomers::Asked => Vec::new(),
        }
    }

    /// `authorize` with a name: a god has decided about somebody who waits to be let in.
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

    /// The connection that controls this body.
    pub fn controller(&self, body: &Name) -> Option<Id> {
        let mut all = self.all.iter();
        all.find_map(|(id, session)| match &session.stage {
            Stage::Playing(seat, _) if seat.body == *body => Some(*id),
            _ => None,
        })
    }

    /// The bodies in the world, each with the connection that controls it.
    pub fn bodies(&self) -> Vec<(&Name, Option<Id>)> {
        let played = self
            .all
            .iter()
            .filter_map(|(id, session)| match &session.stage {
                Stage::Playing(seat, _) => Some((&seat.body, Some(*id))),
                _ => None,
            });
        let adrift = self.adrift.keys().map(|body| (body, None));
        played.chain(adrift).collect()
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
        let Some(Stage::Playing(seat, _)) = self.all.get(&id).map(|session| &session.stage) else {
            return text;
        };
        let line = |wanted| if wanted { &b"\n\r"[..] } else { b"" };
        let compact = outside.reader(&seat.body).compact;
        [line(!typed), &text, line(!compact)].concat()
    }

    /// What the connection reads at the end of a pulse in which it was sent something or typed a
    /// line.
    pub fn prompt(&self, id: Id) -> Prompt {
        let (writing, reading) = match self.all.get(&id).map(|session| &session.stage) {
            Some(Stage::Playing(seat, busy)) => match (&busy.reading, &busy.writing) {
                (None, None) => return Prompt::Game(seat.body.clone()),
                (Some(_), _) => return Prompt::Text(MORE.into()),
                (None, Some(editor)) => (Some(editor), false),
            },
            Some(Stage::Describing(_, editor, pager)) => (Some(editor), pager.is_some()),
            _ => (None, false),
        };
        match writing {
            Some(editor) if !reading => {
                Prompt::Text(format!("{:02}] ", editor.next_line()).into_bytes())
            }
            _ => Prompt::Nothing,
        }
    }
}

/// What a line of somebody in the game was for, if not for what they read.
enum During {
    Command(Name),
    Writing {
        body: Name,
        text: Vec<u8>,
        ends: bool,
    },
}

fn playing(
    seat: &Seat,
    mut busy: Busy,
    line: &[u8],
    answer: &mut login::Answer,
    outside: &mut impl Outside,
) -> (Busy, Option<During>) {
    let reader = outside.reader(&seat.body);
    if let Some(pager) = busy.reading {
        busy.reading = pager.line(line, reader, answer);
        return (busy, None);
    }
    let Some(editor) = &mut busy.writing else {
        return (busy, Some(During::Command(seat.body.clone())));
    };
    let written = login::write(editor, None, line, reader, answer, outside);
    let text = editor.text().to_vec();
    let ends = match written {
        Written::On(reading) => {
            busy.reading = reading;
            false
        }
        Written::Ends => {
            busy.writing = None;
            true
        }
    };
    let body = seat.body.clone();
    (busy, Some(During::Writing { body, text, ends }))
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
            Stage::Refused(_) => At::Refused,
        }
    }

    /// The name that this connection is using, so that another that types it has to give the
    /// password to take it.
    fn name(&self) -> Option<&Name> {
        match self {
            Stage::Name | Stage::TakeOver(None) => None,
            Stage::NewName(name) | Stage::NewPassword(name) => Some(name),
            Stage::Retype(who) => Some(&who.name),
            Stage::Race(rolled) => Some(&rolled.who.name),
            Stage::Sex(raced) => Some(&raced.rolled.who.name),
            Stage::Class(sized) => Some(&sized.raced.rolled.who.name),
            Stage::Behavior(classed) => Some(&classed.sized.raced.rolled.who.name),
            Stage::Approval(newcomer, _) => Some(&newcomer.name),
            Stage::Password { account, .. }
            | Stage::TakeOver(Some(account))
            | Stage::News(account)
            | Stage::Menu(account)
            | Stage::Describing(account, ..)
            | Stage::ChangePassword(account)
            | Stage::RetypeChange(account, _)
            | Stage::Deleting(account)
            | Stage::City(account) => Some(&account.name),
            Stage::Playing(seat, _) => Some(&seat.body),
            Stage::Refused(name) => name.as_ref(),
        }
    }

    /// Let in, with a character that is not in the world.
    fn is_at_menu(&self) -> bool {
        matches!(
            self,
            Stage::News(_)
                | Stage::Menu(_)
                | Stage::Describing(..)
                | Stage::ChangePassword(_)
                | Stage::RetypeChange(..)
                | Stage::Deleting(_)
                | Stage::City(_)
        )
    }
}
