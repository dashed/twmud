//! What a line does that is typed before the game or at the menu: `nanny` in `interpreter.c`.

use super::editor::{Edited, Editor};
use super::making::{self, BEHAVIOR, Choice, Classes, Race, STRENGTH, Scores};
use super::outside::{
    Account, Change, Entry, Help, Load, Name, Newcomer, Outside, Returning, Room, has_come,
    is_there,
};
use super::password::{self, Hash, Password};
use super::player::{Found, Player, Shown};
use super::texts::{self, ECHO_OFF, ECHO_ON, MENU};
use super::{
    Busy, Id, Newcomers, Pager, Reader, Refusal, Sent, Sessions, Site, Stage, Then, decide,
};
use crate::calendar::{SECONDS_IN_A_YEAR, UnixTime};
use crate::channels::entry::{self, Gods, Subject};
use crate::color::colored;
use crate::commands::only_a_number;
use crate::random::Random;
use crate::world::number::RoomNumber;
use crate::world::template::without_space;

impl Stage {
    /// The notice keeps the last read until the next input ends this connection.
    fn locked(account: Option<Account>) -> Stage {
        let (name, spells) = account.map(|a| (Some(a.name), a.menu)).unwrap_or_default();
        Stage::Refused(name, Refusal::Locked(spells))
    }
}

/// Somebody who has a name and a password, and no character yet.
#[derive(Clone, Debug)]
pub(super) struct Named {
    pub(super) name: Name,
    pub(super) hash: Hash,
}

#[derive(Debug)]
pub(super) struct Rolled {
    pub(super) who: Named,
    scores: Scores,
    more_strength: i32,
}

#[derive(Debug)]
pub(super) struct WithRace {
    /// With what the race changes.
    pub(super) rolled: Rolled,
    race: &'static Race,
}

#[derive(Debug)]
pub(super) struct Sized {
    pub(super) raced: WithRace,
    female: bool,
    weight: i32,
    height: i32,
    born: UnixTime,
}

#[derive(Debug)]
pub(super) struct WithClass {
    pub(super) sized: Sized,
    classes: Classes,
}

/// Whether a new character may come in: `act_ptr` in the C++ server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// So many times more they can ask for it.
    Left(u8),
    Accepted,
    Refused,
}

/// How often somebody can ask, and one more.
const REQUESTS: u8 = 4;
/// The most bytes of a description, with the ends of its lines.
const LONGEST_DESCRIPTION: usize = 240;

/// The places of choice 6, and above which level somebody can go there. It lists the last two
/// only from a higher level on than it takes them.
const CITIES: [(Room, i32, i32, &str); 5] = [
    (Room::of(RoomNumber::PORTAL), -1, -1, "1.    Sanctuary\n\r"),
    (Room(1102), -1, -1, "2.    Shire\n\r"),
    (Room(18221), 5, 5, "3.    Mordilnia\n\r"),
    (Room(3606), 5, 10, "4.    New  Thalos\n\r"),
    (Room(16107), 5, 20, "5.    The Gypsy Village\n\r"),
];

/// Where somebody starts who has no other place.
const START: Room = Room::of(RoomNumber::PORTAL);
const START_OF_GODS: Room = Room(1000);
/// Nobody starts here either.
const STORAGE: Room = Room::of(RoomNumber::STORAGE);

/// What a connection is sent for one line.
pub(super) struct Answer {
    id: Id,
    echo: Vec<u8>,
    /// All other text, which may be empty, or nothing at all.
    text: Option<Vec<u8>>,
    turned_away: bool,
    others: Vec<Sent>,
}

impl Answer {
    pub(super) fn new(id: Id) -> Answer {
        Answer {
            id,
            echo: Vec::new(),
            text: None,
            turned_away: false,
            others: Vec::new(),
        }
    }

    pub(super) fn say(&mut self, text: impl AsRef<[u8]>) {
        self.text
            .get_or_insert_default()
            .extend_from_slice(text.as_ref());
    }

    /// The login goes no further. They read why, which nobody does whose connection just ends.
    fn turn_away<T>(&mut self, why: impl AsRef<[u8]>) -> Option<T> {
        self.say(why);
        self.turned_away = true;
        None
    }

    pub(super) fn finish(mut self, ends: bool) -> Vec<Sent> {
        if ends || self.text.is_some() || !self.echo.is_empty() {
            let text = self.text.unwrap_or_default();
            self.others.push(Sent {
                to: self.id,
                echo: self.echo,
                then: match (ends, self.turned_away) {
                    (false, _) => Then::Reads(text),
                    (true, true) => Then::TurnedAway(text),
                    (true, false) => Then::Ends(Vec::new()),
                },
            });
        }
        self.others
    }
}

/// One line, and all that it can reach.
pub(super) struct Step<'a, O> {
    pub host: &'a [u8],
    pub gmcp: bool,
    pub site: Site,
    /// All others.
    pub sessions: &'a mut Sessions,
    pub answer: &'a mut Answer,
    pub outside: &'a mut O,
}

impl<O: Outside> Step<'_, O> {
    /// The next stage, or nothing if the connection ends.
    pub(super) fn line(&mut self, stage: Stage, line: &[u8]) -> Option<Stage> {
        if let Stage::Describing(player, editor, pager) = stage {
            return Some(self.describe(player, editor, pager, line));
        }
        self.answer.echo.extend(ECHO_ON);
        let line = without_space(line);
        match stage {
            Stage::Name => self.name(line),
            Stage::Password { account, wrong } => self.password(account, wrong, line),
            Stage::TakeOver(account) => self.take_over(account, line),
            Stage::NewName(name) => self.new_name(name, line),
            Stage::NewPassword(name) => Some(match self.choose_password(&name, line) {
                None => Stage::NewPassword(name),
                Some(hash) => Stage::Retype(Named { name, hash }),
            }),
            Stage::Retype(who) => Some(if who.hash.is_of(|salt| self.outside.crypt(line, salt)) {
                self.answer.echo.extend(ECHO_ON);
                self.roll(who, 0)
            } else {
                self.no_match();
                Stage::NewPassword(who.name)
            }),
            Stage::Race(rolled) => Some(self.race(rolled, line)),
            Stage::Sex(raced) => Some(self.sex(raced, line)),
            Stage::Class(sized) => Some(self.class(sized, line)),
            Stage::Behavior(classed) => Some(self.behavior(classed, line)),
            Stage::Approval(newcomer, asked) => self.approve(newcomer, asked),
            Stage::News(player) => {
                self.answer.say(MENU);
                if self.sessions.door.locked && player.account().trust == 0 {
                    self.answer.say(texts::LOCKED);
                    return Some(Stage::locked(Some(player.into_account())));
                }
                Some(Stage::Menu(player))
            }
            Stage::Menu(player) => self.menu(player, line),
            Stage::ChangePassword(player) => {
                Some(match self.choose_password(player.name(), line) {
                    None => Stage::ChangePassword(player),
                    Some(hash) => Stage::RetypeChange(player, hash),
                })
            }
            Stage::RetypeChange(player, hash) => Some(self.change_password(player, hash, line)),
            Stage::Deleting(player) => match first(line) {
                b'y' => {
                    self.outside.delete(self.sessions, player.account());
                    self.sessions.was_deleted(player.name(), self.outside);
                    None
                }
                b'n' => {
                    self.answer.say("Ok, you won't be deleted then.\n\r");
                    self.answer.say(MENU);
                    Some(Stage::Menu(player))
                }
                _ => {
                    self.answer.say(texts::YES_OR_NO);
                    Some(Stage::Deleting(player))
                }
            },
            Stage::City(player) => self.city(player, line),
            Stage::Refused(..) => None,
            // The caller has these two, but a line cannot get lost here either.
            stage @ (Stage::Playing(..) | Stage::Describing(..)) => Some(stage),
        }
    }

    /// The notice and time go straight to the client after the echo command.
    fn has_to_wait(&mut self, trust: i32) -> bool {
        let when = decide::closed_at(self.sessions.door.lawful, trust, || {
            let at = self.outside.now();
            (at, self.outside.weekday_hour(at))
        });
        let Some(at) = when else {
            return false;
        };
        self.answer.echo.extend(texts::HOURS.as_bytes());
        self.answer.echo.extend(self.outside.ctime(at));
        self.answer.echo.extend(b"\n\n\r\n\r");
        true
    }

    fn name(&mut self, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            return None;
        }
        // The first line of a web request. A web page can choose its next lines, and one of them
        // could be a name.
        if line.contains(&b'/') {
            return Some(Stage::Refused(None, Refusal::Closed));
        }
        let Some(name) = Name::typed(line) else {
            self.answer.say(texts::ILLEGAL_NAME);
            return Some(Stage::Name);
        };
        let in_use = self.sessions.users(&name).next().is_some();
        match self.load(&name) {
            Load::Unreadable => {
                if !in_use {
                    self.cannot_read(&name);
                }
                self.answer.say(texts::UNREADABLE);
                Some(Stage::Refused(None, Refusal::Closed))
            }
            Load::Found(account) => self.known(account, in_use),
            // Somebody is still making the character.
            Load::Nobody if in_use => Some(self.ask_to_take_over(None)),
            Load::Nobody => {
                if self.has_to_wait(0) {
                    return Some(Stage::locked(None));
                }
                let door = &self.sessions.door;
                if door.locked || door.newcomers == Newcomers::Refused {
                    self.answer.say("Sorry, ");
                    self.answer.say(name.as_bytes());
                    self.answer.say(", no new characters at this time\n\r");
                    return Some(Stage::locked(None));
                }
                if self.outside.is_monster(&name) {
                    self.answer.say(texts::ILLEGAL_NAME);
                    return Some(Stage::Name);
                }
                let name = name.capital();
                self.answer.say("Did I get that right, ");
                self.answer.say(name.as_bytes());
                self.answer.say(" (Y/N)? ");
                Some(Stage::NewName(name))
            }
        }
    }

    /// They have typed the name of a character that has a save.
    fn known(&mut self, account: Account, in_use: bool) -> Option<Stage> {
        let account = match Player::by_name(self.answer.id, account, in_use, &self.sessions.door) {
            Shown::Player(player) => {
                self.close_others(player.account());
                return self.let_in(player, in_use);
            }
            Shown::Stranger(account) => account,
        };
        if in_use {
            return Some(self.ask_to_take_over(Some(account)));
        }
        self.answer.say("Password: ");
        self.answer.echo.extend(ECHO_OFF);
        Some(Stage::Password { account, wrong: 0 })
    }

    fn ask_to_take_over(&mut self, account: Option<Account>) -> Stage {
        self.answer.say(texts::IN_USE);
        self.answer.echo.extend(ECHO_OFF);
        Stage::TakeOver(account)
    }

    fn password(&mut self, account: Account, wrong: u8, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            return None;
        }
        let account = self.read_again(account)?;
        if account.password == Password::Missing {
            self.answer.say(texts::NO_PASSWORD);
            return Some(Stage::Password { account, wrong });
        }
        let account = match Player::by_password(self.answer.id, account, |salt| {
            self.outside.crypt(line, salt)
        }) {
            Shown::Player(player) => return self.let_in(player, false),
            Shown::Stranger(account) => account,
        };
        let Some(wrong) = decide::one_more_wrong(wrong) else {
            let name = account.name.as_bytes();
            self.logs(&[b"Too many attempts: ", name, b" (", self.host, b")"].concat());
            self.answer.say("Too many attempts.\n\r");
            return Some(Stage::locked(Some(account)));
        };
        self.answer.say("Wrong password.\n\rPassword: ");
        self.answer.echo.extend(ECHO_OFF);
        Some(Stage::Password { account, wrong })
    }

    fn take_over(&mut self, account: Option<Account>, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            return self
                .answer
                .turn_away("Sorry zero length password is illegal.\n\r");
        }
        let account = match account {
            Some(account) => self.read_again(account)?,
            None => return self.answer.turn_away(texts::NO_PASSWORD),
        };
        if account.password == Password::Missing {
            return self.answer.turn_away(texts::NO_PASSWORD);
        }
        let player = match Player::by_password(self.answer.id, account, |salt| {
            self.outside.crypt(line, salt)
        }) {
            Shown::Player(player) => player,
            Shown::Stranger(account) => {
                let name = account.name.as_bytes();
                let line = [b"(", self.host, b") failed to CSOCKET  ", name, b"."].concat();
                self.logs_of(&account, Subject::Players, &line);
                return None;
            }
        };
        self.close_others(player.account());
        self.let_in(player, true)
    }

    /// Whoever uses this name gives way, the newest first.
    fn close_others(&mut self, account: &Account) {
        let name = &account.name;
        let users: Vec<Id> = self.sessions.users(name).collect();
        let player = self.sessions.controller(name);
        let plays: Vec<bool> = users.iter().map(|id| player == Some(*id)).collect();
        for id in users.into_iter().take(decide::how_many_end(&plays)) {
            let name = name.as_bytes();
            let line = if player == Some(id) {
                self.answer.say("Csocketed.\n\r");
                [name, b" was CSOCKETED by (", self.host, b")."].concat()
            } else {
                [name, b" closing non-playing socket."].concat()
            };
            self.sessions.leave(id, true, self.outside);
            self.answer.others.push(Sent::end(id, ""));
            self.logs_of(account, Subject::Players, &line);
        }
    }

    /// All that is read of a save comes from here. Whose it is, the name of its file says, and not
    /// the one in it (compat/0178): else one body could have two seats.
    fn load(&mut self, name: &Name) -> Load {
        let mut load = self.outside.load(self.sessions, name);
        if let Load::Found(account) = &mut load
            && let Some(corrected) = name.replacement_for(account.name.as_bytes())
        {
            account.name = corrected;
        }
        load
    }

    /// The save as it is now, or the end if it cannot be read any more. Somebody else may have
    /// changed it since the name was typed, and only what is in it now counts.
    fn read_again(&mut self, account: Account) -> Option<Account> {
        // One without a password is not read again.
        if account.password == Password::Missing {
            return Some(account);
        }
        match self.load(&account.name) {
            Load::Found(account) => Some(account),
            Load::Nobody | Load::Unreadable => {
                self.cannot_read(&account.name);
                self.answer.turn_away(texts::UNREADABLE)
            }
        }
    }

    fn cannot_read(&mut self, name: &Name) {
        self.logs(&[b"Cannot read the player file of ", name.as_bytes()].concat());
    }

    /// The gods read this as an error, as whatever nobody has given another subject.
    fn logs(&mut self, line: &[u8]) {
        let entry = entry::Entry::new(Subject::Errors, Gods::All, line);
        self.outside.logs(self.sessions, entry);
    }

    /// Only those gods read it who may see this player.
    fn logs_of(&mut self, account: &Account, subject: Subject, line: &[u8]) {
        let entry = entry::Entry::new(subject, Gods::From(account.unseen_below), line);
        self.outside.logs(self.sessions, entry);
    }

    /// To the body, if there is one in the world that nobody controls, or else to the news.
    fn let_in(&mut self, player: Player, took_over: bool) -> Option<Stage> {
        if !took_over && self.has_to_wait(player.account().trust) {
            return Some(Stage::locked(Some(player.into_account())));
        }
        let from = Returning {
            host: self.host,
            took_over,
        };
        let adrift = self.sessions.adrift.has(player.name());
        if adrift && self.outside.is_denied(player.name()) {
            return self.answer.turn_away(texts::DENIED);
        }
        let player =
            match self
                .sessions
                .adrift
                .back(self.answer.id, player, &mut self.sessions.connected)
            {
                Found::Refused => return None,
                Found::Seat(seat) => {
                    self.answer.echo.extend(ECHO_ON);
                    self.answer.say("Reconnecting.\n\r");
                    let back = self.outside.back(self.sessions, &seat, from);
                    self.answer.say(back.told);
                    self.last_host(back.host);
                    self.answer.say(back.entered);
                    return Some(Stage::Playing(Busy::default()));
                }
                Found::NoBody(player) => player,
            };
        let account = player.account();
        let line = has_come(account.name.as_bytes(), from, false);
        self.logs_of(account, Subject::Connections, &line);
        let is_god = account.trust > 0 && account.name.as_bytes() != b"Lansing";
        self.news(is_god, account.reader.colors);
        self.last_host(account.host.clone());
        self.answer.say(texts::PRESS_RETURN);
        Some(Stage::News(player))
    }

    fn news(&mut self, is_god: bool, colors: bool) {
        let text = colored(&self.outside.today(is_god), colors);
        self.answer.say(text);
    }

    fn last_host(&mut self, host: Option<Vec<u8>>) {
        if let Some(host) = host {
            let text = [b"\n\rLast connected from: ", &host[..], b"\n\r"].concat();
            self.answer.say(text);
        }
    }

    // ---- A new character ----

    fn new_name(&mut self, name: Name, line: &[u8]) -> Option<Stage> {
        match first(line) {
            b'y' => {
                self.answer.say("New character.\n\r");
                if self.site == Site::NoNewcomers {
                    let line = [b"Request for new char ", name.as_bytes(), b" denied from ["];
                    self.logs(&[&line.concat()[..], self.host, b"] (siteban)"].concat());
                    self.answer.say(texts::NOT_FROM_HERE);
                    return Some(Stage::Refused(Some(name), Refusal::Closed));
                }
                self.answer.say("Give me a password for ");
                self.answer.say(name.as_bytes());
                self.answer.say(": ");
                self.answer.echo.extend(ECHO_OFF);
                Some(Stage::NewPassword(name))
            }
            b'n' => {
                self.answer.say("Ok, what IS it, then? ");
                Some(Stage::Name)
            }
            _ => {
                self.answer.say(texts::YES_OR_NO);
                Some(Stage::NewName(name))
            }
        }
    }

    /// The hash of a new password, or nothing if it cannot be one. Either way the next line is a
    /// password.
    fn choose_password(&mut self, name: &Name, line: &[u8]) -> Option<Hash> {
        self.answer.echo.extend([ECHO_ON, ECHO_OFF].concat());
        let hash = password::hashed(self.outside, name, line);
        self.answer.say(match hash {
            Some(_) => "Please retype password: ",
            None => "Illegal password.\n\rPassword: ",
        });
        hash
    }

    fn no_match(&mut self) {
        self.answer.echo.extend([ECHO_ON, ECHO_OFF].concat());
        self.answer
            .say("Passwords don't match.\n\rRetype password: ");
    }

    fn roll(&mut self, who: Named, more_strength: i32) -> Stage {
        let rolled = Rolled {
            who,
            scores: making::roll(self.outside.random()),
            more_strength,
        };
        self.ask_race(rolled)
    }

    fn ask_race(&mut self, rolled: Rolled) -> Stage {
        self.answer.say("You qualify to be:\n\r");
        let races = Race::choices(&rolled.scores);
        self.list(races.iter().map(|race| race.name), 40);
        self.answer.say("\n\rFor help type '?'. \n\r RACE:  ");
        Stage::Race(rolled)
    }

    /// Choices with their numbers, in two columns of this width.
    fn list(&mut self, choices: impl Iterator<Item = &'static str>, width: usize) {
        for (choice, number) in choices.zip(1..) {
            let choice = format!("{number}) {choice}");
            self.answer.say(format!("{choice:<width$}"));
            if number % 2 == 0 {
                self.answer.say("\n\r");
            }
        }
    }

    fn race(&mut self, rolled: Rolled, line: &[u8]) -> Stage {
        let races = Race::choices(&rolled.scores);
        let Some(race) = only_a_number(line).and_then(|n| chosen(&races, n)) else {
            self.answer.say(if first(line) == b'?' {
                texts::NO_HELP
            } else {
                "\n\rThat's not a valid race, please try again.\n\r"
            });
            return self.ask_race(rolled);
        };
        let mut rolled = rolled;
        for (score, change) in rolled.scores.iter_mut().zip(race.changes) {
            *score += change;
        }
        rolled.more_strength = match rolled.scores[STRENGTH] {
            18 => self.outside.random().number(0, 100),
            strength if strength > 18 => 100,
            _ => 0,
        };
        self.answer.say("What is your sex? M)ale F)emale\n\r");
        Stage::Sex(WithRace { rolled, race })
    }

    fn sex(&mut self, raced: WithRace, line: &[u8]) -> Stage {
        let female = match first(line) {
            b'm' => false,
            b'f' => true,
            _ => {
                self.answer.say("That's not a sex..\n\rWhat IS your sex? :");
                return Stage::Sex(raced);
            }
        };
        let [his_weight, his_height, her_weight, her_height, age] = raced.race.sizes;
        let (weight, height) = if female {
            (her_weight, her_height)
        } else {
            (his_weight, his_height)
        };
        let weight = weight.draw(self.outside.random());
        let height = height.draw(self.outside.random());
        let age = age.draw(self.outside.random());
        let born = UnixTime(self.outside.now().0 - i64::from(age) * SECONDS_IN_A_YEAR);
        self.ask_class(Sized {
            raced,
            female,
            weight,
            height,
            born,
        })
    }

    fn ask_class(&mut self, mut sized: Sized) -> Stage {
        self.answer.say("\n\rYou can choose to be a:\n\r");
        let race = sized.raced.race;
        let scores = &mut sized.raced.rolled.scores;
        let mut careers = race.careers(scores);
        while careers.is_empty() {
            // With these scores they can be nothing. They get others, without what the race
            // changes, and are not told.
            *scores = making::roll(self.outside.random());
            while !race.allows(scores) {
                *scores = making::roll(self.outside.random());
            }
            careers = race.careers(scores);
        }
        let scores = making::list(scores);
        self.list(careers.iter().map(|Choice(name, _)| *name), 40);
        self.answer
            .say("\n\r\n\rYour current attributes are:\n\r\n\r  ");
        self.answer.say(scores);
        self.answer.say("\n\r");
        self.answer.say(texts::CLASS);
        Stage::Class(sized)
    }

    fn class(&mut self, sized: Sized, line: &[u8]) -> Stage {
        let careers = sized.raced.race.careers(&sized.raced.rolled.scores);
        let refusal = match only_a_number(line).map(|n| chosen(&careers, n)) {
            Some(Some(Choice(_, classes))) => {
                return self.ask_behavior(WithClass { sized, classes });
            }
            Some(None) => "\n\rNumber out of range, please try again.\n\r",
            None => match first(line) {
                b'?' => texts::NO_HELP,
                b'r' => {
                    self.answer.say(texts::REROLL);
                    let Rolled {
                        who, more_strength, ..
                    } = sized.raced.rolled;
                    return self.roll(who, more_strength);
                }
                _ => "\n\rThat's not a valid class, please try again.\n\r",
            },
        };
        self.answer.say(refusal);
        self.ask_class(sized)
    }

    fn ask_behavior(&mut self, classed: WithClass) -> Stage {
        self.answer
            .say("How did you find yourself behaving as you grew up?\n\r");
        let choices = classed.classes.behavior(classed.sized.raced.race);
        self.list(choices.iter().map(|choice| BEHAVIOR[*choice].0), 30);
        self.answer.say("\n\rBehavior:");
        Stage::Behavior(classed)
    }

    fn behavior(&mut self, classed: WithClass, line: &[u8]) -> Stage {
        let choices = classed.classes.behavior(classed.sized.raced.race);
        let refusal = match (only_a_number(line), &choices[..]) {
            (None, _) => "\n\rThat's not a valid choice, try again.\n\r",
            // Where there is one choice, any number is good.
            (Some(_), [only]) => return self.made(classed, BEHAVIOR[*only].1),
            (Some(number), _) => match chosen(&choices, number) {
                Some(choice) => return self.made(classed, BEHAVIOR[choice].1),
                None => "That is not a possible selection.\n\r",
            },
        };
        self.answer.say(refusal);
        self.ask_behavior(classed)
    }

    fn made(&mut self, classed: WithClass, alignment: i32) -> Stage {
        let WithClass { sized, classes } = classed;
        let WithRace { rolled, race } = sized.raced;
        let newcomer = Newcomer {
            name: rolled.who.name,
            hash: rolled.who.hash,
            race,
            female: sized.female,
            classes,
            scores: rolled.scores,
            more_strength: rolled.more_strength,
            alignment,
            gold: self.outside.random().number(15000, 25000),
            weight: sized.weight,
            height: sized.height,
            born: sized.born,
        };
        self.answer.say("\n\rHit Enter\n\r");
        // Who did not have to ask has no request, should that change before the next line.
        let asked = match self.sessions.door.newcomers {
            Newcomers::Asked => Asked::Left(REQUESTS),
            Newcomers::Welcome | Newcomers::Refused => Asked::Refused,
        };
        Stage::Approval(newcomer, asked)
    }

    fn approve(&mut self, newcomer: Newcomer, asked: Asked) -> Option<Stage> {
        let door = self.sessions.door;
        let newcomer = match Player::who_made(
            self.answer.id,
            newcomer,
            &door,
            asked == Asked::Accepted,
            |one| self.outside.create(self.sessions, one, self.host),
        ) {
            Ok(player) => {
                self.news(false, self.gmcp);
                self.answer.say(texts::PRESS_RETURN);
                return Some(Stage::News(player));
            }
            Err(waiting) => waiting,
        };
        let Asked::Left(left) = asked else {
            return None;
        };
        let left = left.saturating_sub(1);
        let name = newcomer.name.as_bytes();
        self.logs(&[name, b" (", self.host, b") new player."].concat());
        self.logs(&[b"type Auth(orize) ", name, b" yes, to allow into game."].concat());
        self.answer.say(texts::ATTENTION);
        self.answer
            .say(format!("You have {left} requests remaining.\n\r"));
        if left == 0 {
            return self.answer.turn_away("Goodbye.");
        }
        self.answer.say("Please Wait.\n\r");
        Some(Stage::Approval(newcomer, Asked::Left(left)))
    }

    // ---- The menu ----

    fn menu(&mut self, mut player: Player, line: &[u8]) -> Option<Stage> {
        match first(line) {
            b'0' => None,
            b'1' => {
                let account = player.account();
                let stays = account.room.is_one() && self.outside.is_room(account.room);
                let room = if stays { account.room } else { account.home };
                self.enter(player, room)
            }
            b'2' => {
                self.answer
                    .say("Enter a text you'd like others to see when they look at you.\n\r");
                self.answer.say("Terminate with a '@'.\n\r");
                if let Some(old) = player.description().take() {
                    self.answer.say("Old description :\n\r");
                    self.answer.say(old);
                }
                let editor = Editor::new(Vec::new(), LONGEST_DESCRIPTION);
                Some(Stage::Describing(player, editor, None))
            }
            b'3' => {
                let story = &self.sessions.story;
                self.answer.say(story);
                Some(Stage::Menu(player))
            }
            b'4' => {
                self.answer.say("Enter a new password: ");
                self.answer.echo.extend(ECHO_OFF);
                Some(Stage::ChangePassword(player))
            }
            b'5' if player.account().protected => {
                self.answer.say(
                    "Your character is protected from deletion, please see a god to have this \
                     removed.\n\r",
                );
                self.answer.say(MENU);
                Some(Stage::Menu(player))
            }
            b'5' => {
                self.answer
                    .say("Do you really wish to delete your character and equipment?.\n\r");
                Some(Stage::Deleting(player))
            }
            b'6' => {
                self.answer.say("Where would you like to enter?\n\r");
                for (_, _, shown_above, text) in CITIES {
                    if player.account().level > shown_above {
                        self.answer.say(text);
                    }
                }
                self.answer.say("Your choice? ");
                Some(Stage::City(player))
            }
            _ => {
                self.answer.say("Invalid option.\n\r");
                self.answer.say(MENU);
                Some(Stage::Menu(player))
            }
        }
    }

    fn city(&mut self, player: Player, line: &[u8]) -> Option<Stage> {
        let account = player.account();
        let choice = first(line).wrapping_sub(b'1');
        let refusal = if ![Room::NOWHERE, Room::AUTO_SAVED].contains(&account.room) {
            "This choice is only valid when you have been auto-saved\n\r"
        } else {
            match CITIES.get(usize::from(choice)) {
                Some((room, above, ..)) if account.level > *above => {
                    return self.enter(player, *room);
                }
                Some(_) => "You aren't powerful enough for there.\n\r",
                None => "That was an illegal choice.\n\r",
            }
        };
        self.answer.say(refusal);
        Some(Stage::Menu(player))
    }

    fn enter(&mut self, player: Player, room: Room) -> Option<Stage> {
        // enter_game says this with the name and invisibility at the menu, before read_or_close.
        let line = [b"Loading ", player.name().as_bytes(), b"'s equipment"].concat();
        self.logs_of(player.account(), Subject::Players, &line);
        // Only what is in the save now comes in, but for where they were.
        let from = player.account().room;
        let Load::Found(account) = self.load(player.name()) else {
            self.cannot_read(player.name());
            return self.answer.turn_away(texts::UNREADABLE);
        };
        if account.denied {
            return self.answer.turn_away(texts::DENIED);
        }
        let room = match room {
            room if room.is_one() && room != STORAGE && self.outside.is_room(room) => room,
            _ if account.trust != 0 => START_OF_GODS,
            _ => START,
        };
        // This connection is out while its line is answered. Nobody else may hold
        // the seat or be at its menu when we issue the right to bring the body in.
        let adrift = self.sessions.adrift.has(&account.name);
        let at_menu = self.sessions.at_menu(&account.name);
        let arrival = player.enters(
            self.answer.id,
            &mut self.sessions.connected,
            account,
            adrift,
            at_menu,
        )?;
        let name = arrival.body().clone();
        let entry = Entry {
            arrival,
            sees_colors: self.gmcp,
            room,
            from,
            host: self.host,
        };
        let Ok(text) = self.outside.enter(self.sessions, entry) else {
            // The body could not be read. Its connection must no longer reserve the name.
            drop(self.sessions.connected.release(self.answer.id));
            return self.answer.turn_away(texts::UNREADABLE);
        };
        self.answer.say(text);
        let (host, outside) = (self.host, &mut *self.outside);
        self.sessions.has_entered(&name, host, outside);
        Some(Stage::Playing(Busy::default()))
    }

    fn change_password(&mut self, mut player: Player, hash: Hash, line: &[u8]) -> Stage {
        if !hash.is_of(|salt| self.outside.crypt(line, salt)) {
            self.no_match();
            return Stage::ChangePassword(player);
        }
        self.answer.echo.extend(ECHO_ON);
        let done = self
            .outside
            .change(self.sessions, player.name(), Change::Password(&hash));
        self.answer.say(if is_there(done) {
            "\n\rDone.\n\r"
        } else {
            "\n\rYour password could not be changed.\n\r"
        });
        self.answer.say(MENU);
        player.has_changed_password(hash);
        Stage::Menu(player)
    }

    fn describe(
        &mut self,
        mut player: Player,
        mut editor: Editor,
        reading: Option<Pager>,
        line: &[u8],
    ) -> Stage {
        let reader = player.account().reader;
        match write(&mut editor, reading, line, reader, self.answer) {
            Written::On(reading) => return Stage::Describing(player, editor, reading),
            Written::Help(topic) => {
                let help = self.outside.help(self.sessions, &topic);
                let more = self.answer.help(help, reader);
                return Stage::Describing(player, editor, more);
            }
            Written::Ends => {}
        }
        let text = editor.into_text();
        let change = Change::Description(&text);
        if !is_there(self.outside.change(self.sessions, player.name(), change)) {
            self.answer
                .say("Your description could not be changed.\n\r");
        }
        self.answer.say(MENU);
        *player.description() = Some(text);
        Stage::Menu(player)
    }
}

/// The letter that a line begins with, as a small one, or 0.
fn first(line: &[u8]) -> u8 {
    line.first().map_or(0, u8::to_ascii_lowercase)
}

/// The choice with this number, which counts from 1.
fn chosen<T: Copy>(choices: &[T], number: i32) -> Option<T> {
    let place = usize::try_from(number).ok()?.checked_sub(1)?;
    choices.get(place).copied()
}

/// How a text goes on after a line.
pub(super) enum Written {
    /// And whether the writer is reading something now.
    On(Option<Pager>),
    Help(Vec<u8>),
    Ends,
}

impl Answer {
    pub(super) fn help(&mut self, help: Help, reader: Reader) -> Option<Pager> {
        self.say("\n\r");
        match help {
            Help::Long(text) => {
                let (page, more) = Pager::show(text, reader);
                self.say(page);
                more
            }
            Help::Short(text) => {
                self.say(text);
                None
            }
        }
    }
}

/// A line of somebody who writes. Pages that they have not read to the end get it first.
pub(super) fn write(
    editor: &mut Editor,
    reading: Option<Pager>,
    line: &[u8],
    reader: Reader,
    answer: &mut Answer,
) -> Written {
    if let Some(pager) = reading {
        return Written::On(pager.line(line, reader, answer));
    }
    edited(editor.line(line), reader, answer)
}

pub(super) fn edited(edited: Edited, reader: Reader, answer: &mut Answer) -> Written {
    match edited {
        Edited::Goes => Written::On(None),
        Edited::Told(text) => {
            answer.say(text);
            Written::On(None)
        }
        Edited::Pages(text) => {
            let (page, more) = Pager::show(text, reader);
            answer.say(page);
            Written::On(more)
        }
        Edited::Help(topic) => Written::Help(topic),
        Edited::Done(text) => {
            if let Some(text) = text {
                answer.say(text);
            }
            Written::Ends
        }
    }
}
