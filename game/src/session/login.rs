//! What a line does that is typed before the game or at the menu: `nanny` in `interpreter.c`.

use super::color::colored;
use super::editor::{Edited, Editor};
use super::making::{self, BEHAVIOR, Choice, Classes, Race, STRENGTH, Scores};
use super::outside::{Account, Change, Entry, Help, Load, Name, Newcomer, Outside, Room};
use super::password::{Hash, Password, Salt};
use super::texts::{self, ECHO_OFF, ECHO_ON, MENU};
use super::{Busy, Id, Newcomers, Pager, Reader, Sent, Sessions, Site, Stage};
use crate::calendar::{SECONDS_IN_A_YEAR, UnixTime};
use crate::commands::without_space;
use crate::random::Random;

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
/// How many wrong passwords end it.
const TRIES: u8 = 3;
/// The most bytes of a password, of which `crypt` looks at eight.
const LONGEST_PASSWORD: usize = 10;
/// The most bytes of a description, with the ends of its lines.
const LONGEST_DESCRIPTION: usize = 240;

/// The places of choice 6, and above which level somebody can go there. It lists the last two
/// only from a higher level on than it takes them.
const CITIES: [(Room, i32, i32, &str); 5] = [
    (Room(3001), -1, -1, "1.    Sanctuary\n\r"),
    (Room(1102), -1, -1, "2.    Shire\n\r"),
    (Room(18221), 5, 5, "3.    Mordilnia\n\r"),
    (Room(3606), 5, 10, "4.    New  Thalos\n\r"),
    (Room(16107), 5, 20, "5.    The Gypsy Village\n\r"),
];

/// Where somebody starts who has no other place.
const START: Room = Room(3001);
const START_OF_GODS: Room = Room(1000);
/// Nobody starts here either.
const LIMBO: Room = Room(3);

/// What a connection is sent for one line.
pub(super) struct Answer {
    id: Id,
    echo: Vec<u8>,
    /// All other text, which may be empty, or nothing at all.
    text: Option<Vec<u8>>,
    others: Vec<Sent>,
}

impl Answer {
    pub(super) fn new(id: Id) -> Answer {
        Answer {
            id,
            echo: Vec::new(),
            text: None,
            others: Vec::new(),
        }
    }

    pub(super) fn say(&mut self, text: impl AsRef<[u8]>) {
        self.text
            .get_or_insert_default()
            .extend_from_slice(text.as_ref());
    }

    pub(super) fn finish(mut self, closed: bool) -> Vec<Sent> {
        if closed || self.text.is_some() || !self.echo.is_empty() {
            self.others.push(Sent {
                to: self.id,
                echo: self.echo,
                text: self.text.unwrap_or_default(),
                closed,
            });
        }
        self.others
    }
}

/// One line, and all that it can reach.
pub(super) struct Step<'a, O, R> {
    pub host: &'a [u8],
    pub gmcp: bool,
    pub site: Site,
    /// All others.
    pub sessions: &'a mut Sessions,
    pub answer: &'a mut Answer,
    pub outside: &'a mut O,
    pub random: &'a mut R,
}

impl<O: Outside, R: Random> Step<'_, O, R> {
    /// The next stage, or nothing if the connection ends.
    pub(super) fn line(&mut self, stage: Stage, line: &[u8]) -> Option<Stage> {
        if let Stage::Describing(account, editor, pager) = stage {
            return Some(self.describe(account, editor, pager, line));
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
            Stage::News(account) => {
                self.answer.say(MENU);
                if self.sessions.door.locked && account.trust == 0 {
                    self.answer.say(texts::LOCKED);
                    return Some(Stage::Refused(Some(account.name)));
                }
                Some(Stage::Menu(account))
            }
            Stage::Menu(account) => self.menu(account, line),
            Stage::ChangePassword(account) => {
                Some(match self.choose_password(&account.name, line) {
                    None => Stage::ChangePassword(account),
                    Some(hash) => Stage::RetypeChange(account, hash),
                })
            }
            Stage::RetypeChange(account, hash) => Some(self.change_password(account, hash, line)),
            Stage::Deleting(account) => match first(line) {
                b'y' => {
                    self.outside.delete(&account);
                    None
                }
                b'n' => {
                    self.answer.say("Ok, you won't be deleted then.\n\r");
                    self.answer.say(MENU);
                    Some(Stage::Menu(account))
                }
                _ => {
                    self.answer.say(texts::YES_OR_NO);
                    Some(Stage::Deleting(account))
                }
            },
            Stage::City(account) => self.city(account, line),
            Stage::Refused(_) => None,
            // The caller has these two, but a line cannot get lost here either.
            stage @ (Stage::Playing(..) | Stage::Describing(..)) => Some(stage),
        }
    }

    fn name(&mut self, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            return None;
        }
        // The first line of a web request. A web page can choose its next lines, and one of them
        // could be a name.
        if line.contains(&b'/') {
            return Some(Stage::Refused(None));
        }
        let Some(name) = Name::typed(line) else {
            self.answer.say(texts::ILLEGAL_NAME);
            return Some(Stage::Name);
        };
        let in_use = self.sessions.users(&name).next().is_some();
        match self.load(&name) {
            Load::Unreadable => {
                self.answer.say(texts::UNREADABLE);
                Some(Stage::Refused(None))
            }
            Load::Found(account)
                if !self.sessions.door.passwords && account.password != Password::Missing =>
            {
                if in_use {
                    self.close_others(&account.name);
                }
                self.let_in(account)
            }
            found if in_use => {
                self.answer.say(texts::IN_USE);
                self.answer.echo.extend(ECHO_OFF);
                Some(Stage::TakeOver(match found {
                    Load::Found(account) => Some(account),
                    _ => None,
                }))
            }
            Load::Found(account) if !self.sessions.door.passwords => self.let_in(account),
            Load::Found(account) => {
                self.answer.say("Password: ");
                self.answer.echo.extend(ECHO_OFF);
                Some(Stage::Password { account, wrong: 0 })
            }
            Load::Nobody => {
                let door = &self.sessions.door;
                if door.locked || door.newcomers == Newcomers::Refused {
                    self.answer.say("Sorry, ");
                    self.answer.say(name.as_bytes());
                    self.answer.say(", no new characters at this time\n\r");
                    return Some(Stage::Refused(None));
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

    fn password(&mut self, account: Account, wrong: u8, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            return None;
        }
        let account = self.read_again(account)?;
        if account.password == Password::Missing {
            self.answer.say(texts::NO_PASSWORD);
            return Some(Stage::Password { account, wrong });
        }
        if account.password.is(|salt| self.outside.crypt(line, salt)) {
            return self.let_in(account);
        }
        let wrong = wrong + 1;
        if wrong >= TRIES {
            self.answer.say("Too many attempts.\n\r");
            return Some(Stage::Refused(Some(account.name)));
        }
        self.answer.say("Wrong password.\n\rPassword: ");
        self.answer.echo.extend(ECHO_OFF);
        Some(Stage::Password { account, wrong })
    }

    fn take_over(&mut self, account: Option<Account>, line: &[u8]) -> Option<Stage> {
        if line.is_empty() {
            self.answer
                .say("Sorry zero length password is illegal.\n\r");
            return None;
        }
        let account = match account {
            Some(account) => self.read_again(account)?,
            None => {
                self.answer.say(texts::NO_PASSWORD);
                return None;
            }
        };
        if account.password == Password::Missing {
            self.answer.say(texts::NO_PASSWORD);
            return None;
        }
        if !account.password.is(|salt| self.outside.crypt(line, salt)) {
            return None;
        }
        self.close_others(&account.name);
        self.let_in(account)
    }

    /// The newest first, up to one that plays the character. There is none that could come in
    /// among those that are left: they are asked for the password of a name that is in use.
    fn close_others(&mut self, name: &Name) {
        let users: Vec<Id> = self.sessions.users(name).collect();
        for id in users {
            let plays = self.sessions.controller(name) == Some(id);
            if plays {
                self.answer.say("Csocketed.\n\r");
            }
            self.sessions.leave(id, true, self.outside);
            self.answer.others.push(Sent::end(id, ""));
            if plays {
                break;
            }
        }
    }

    /// All that is read of a save comes from here. One that has the name of somebody else in it is
    /// not theirs, and counts as damaged (compat/0099): it would give one body two seats.
    fn load(&mut self, name: &Name) -> Load {
        match self.outside.load(name) {
            Load::Found(account) if account.name != *name => Load::Unreadable,
            load => load,
        }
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
                self.answer.say(texts::UNREADABLE);
                None
            }
        }
    }

    /// To the body, if there is one in the world that nobody controls, or else to the news.
    fn let_in(&mut self, account: Account) -> Option<Stage> {
        if let Some(seat) = self.sessions.adrift.remove(&account.name) {
            if self.outside.is_denied(&seat.body) {
                self.answer.say(texts::DENIED);
                self.sessions.adrift.insert(account.name, seat);
                return None;
            }
            self.answer.echo.extend(ECHO_ON);
            self.answer.say("Reconnecting.\n\r");
            let back = self.outside.back(&seat.body, self.host);
            self.answer.say(back.told);
            self.last_host(back.host);
            return Some(Stage::Playing(seat, Busy::default()));
        }
        let is_god = account.trust > 0 && account.name.as_bytes() != b"Lansing";
        self.news(is_god, account.reader.colors);
        self.last_host(account.host.clone());
        self.answer.say(texts::PRESS_RETURN);
        Some(Stage::News(account))
    }

    fn news(&mut self, is_god: bool, colors: bool) {
        let news = &self.sessions.news;
        let text = if is_god { &news.for_gods } else { &news.today };
        let text = colored(text, colors);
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
                    self.answer.say(texts::NOT_FROM_HERE);
                    return Some(Stage::Refused(Some(name)));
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
        if line.is_empty() || line.len() > LONGEST_PASSWORD {
            self.answer.say("Illegal password.\n\rPassword: ");
            return None;
        }
        let hash = self.outside.crypt(line, Salt::of(name));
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
            scores: making::roll(self.random),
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
        let Some(race) = number(line).and_then(|n| chosen(&races, n)) else {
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
            18 => self.random.number(0, 100),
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
        let weight = weight.draw(self.random);
        let height = height.draw(self.random);
        let age = age.draw(self.random);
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
            *scores = making::roll(self.random);
            while !race.allows(scores) {
                *scores = making::roll(self.random);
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
        let refusal = match number(line).map(|n| chosen(&careers, n)) {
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
        let refusal = match (number(line), &choices[..]) {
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
            gold: self.random.number(15000, 25000),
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
        let door = &self.sessions.door;
        let open = door.newcomers == Newcomers::Welcome || door.nobody_yet;
        let left = match asked {
            Asked::Accepted => None,
            _ if open => None,
            Asked::Refused => return None,
            Asked::Left(left) => Some(left.saturating_sub(1)),
        };
        let Some(left) = left else {
            self.outside.create(&newcomer, self.host);
            self.news(false, self.gmcp);
            self.answer.say(texts::PRESS_RETURN);
            return Some(Stage::News(Account::new(newcomer.name, newcomer.hash)));
        };
        self.answer.say(texts::ATTENTION);
        self.answer
            .say(format!("You have {left} requests remaining.\n\r"));
        if left == 0 {
            self.answer.say("Goodbye.");
            return None;
        }
        self.answer.say("Please Wait.\n\r");
        Some(Stage::Approval(newcomer, Asked::Left(left)))
    }

    // ---- The menu ----

    fn menu(&mut self, mut account: Account, line: &[u8]) -> Option<Stage> {
        match first(line) {
            b'0' => None,
            b'1' => {
                let stays = account.room.is_one() && self.outside.is_room(account.room);
                let room = if stays { account.room } else { account.home };
                self.enter(&account, room)
            }
            b'2' => {
                self.answer
                    .say("Enter a text you'd like others to see when they look at you.\n\r");
                self.answer.say("Terminate with a '@'.\n\r");
                if let Some(old) = account.description.take() {
                    self.answer.say("Old description :\n\r");
                    self.answer.say(old);
                }
                let editor = Editor::new(Vec::new(), LONGEST_DESCRIPTION);
                Some(Stage::Describing(account, editor, None))
            }
            b'3' => {
                let story = &self.sessions.news.story;
                self.answer.say(story);
                Some(Stage::Menu(account))
            }
            b'4' => {
                self.answer.say("Enter a new password: ");
                self.answer.echo.extend(ECHO_OFF);
                Some(Stage::ChangePassword(account))
            }
            b'5' if account.protected => {
                self.answer.say(
                    "Your character is protected from deletion, please see a god to have this \
                     removed.\n\r",
                );
                self.answer.say(MENU);
                Some(Stage::Menu(account))
            }
            b'5' => {
                self.answer
                    .say("Do you really wish to delete your character and equipment?.\n\r");
                Some(Stage::Deleting(account))
            }
            b'6' => {
                self.answer.say("Where would you like to enter?\n\r");
                for (_, _, shown_above, text) in CITIES {
                    if account.level > shown_above {
                        self.answer.say(text);
                    }
                }
                self.answer.say("Your choice? ");
                Some(Stage::City(account))
            }
            _ => {
                self.answer.say("Invalid option.\n\r");
                self.answer.say(MENU);
                Some(Stage::Menu(account))
            }
        }
    }

    fn city(&mut self, account: Account, line: &[u8]) -> Option<Stage> {
        let choice = first(line).wrapping_sub(b'1');
        let refusal = if ![Room::NOWHERE, Room::AUTO_SAVED].contains(&account.room) {
            "This choice is only valid when you have been auto-saved\n\r"
        } else {
            match CITIES.get(usize::from(choice)) {
                Some((room, above, ..)) if account.level > *above => {
                    return self.enter(&account, *room);
                }
                Some(_) => "You aren't powerful enough for there.\n\r",
                None => "That was an illegal choice.\n\r",
            }
        };
        self.answer.say(refusal);
        Some(Stage::Menu(account))
    }

    fn enter(&mut self, account: &Account, room: Room) -> Option<Stage> {
        // Only what is in the save now comes in. But where they slept is known: after a quit or
        // rent in this connection it is nowhere, so that the time at the menu heals nothing.
        let rested = account.room.is_one();
        let Load::Found(account) = self.load(&account.name) else {
            self.answer.say(texts::UNREADABLE);
            return None;
        };
        if account.denied {
            self.answer.say(texts::DENIED);
            return None;
        }
        let room = match room {
            room if room.is_one() && room != LIMBO && self.outside.is_room(room) => room,
            _ if account.trust != 0 => START_OF_GODS,
            _ => START,
        };
        let entry = Entry {
            name: &account.name,
            room,
            rested,
            host: self.host,
        };
        let Ok(text) = self.outside.enter(entry) else {
            self.answer.say(texts::UNREADABLE);
            return None;
        };
        self.answer.say(text);
        Some(Stage::Playing(
            self.sessions.new_seat(account.name),
            Busy::default(),
        ))
    }

    fn change_password(&mut self, mut account: Account, hash: Hash, line: &[u8]) -> Stage {
        if !hash.is_of(|salt| self.outside.crypt(line, salt)) {
            self.no_match();
            return Stage::ChangePassword(account);
        }
        self.answer.echo.extend(ECHO_ON);
        let done = self.outside.change(&account.name, Change::Password(&hash));
        self.answer.say(if done {
            "\n\rDone.\n\r"
        } else {
            "\n\rYour password could not be changed.\n\r"
        });
        self.answer.say(MENU);
        account.password = Password::Hash(hash);
        Stage::Menu(account)
    }

    fn describe(
        &mut self,
        mut account: Account,
        mut editor: Editor,
        reading: Option<Pager>,
        line: &[u8],
    ) -> Stage {
        let written = write(
            &mut editor,
            reading,
            line,
            account.reader,
            self.answer,
            self.outside,
        );
        if let Written::On(reading) = written {
            return Stage::Describing(account, editor, reading);
        }
        let text = editor.into_text();
        let change = Change::Description(&text);
        if !self.outside.change(&account.name, change) {
            self.answer
                .say("Your description could not be changed.\n\r");
        }
        self.answer.say(MENU);
        account.description = Some(text);
        Stage::Menu(account)
    }
}

/// The letter that a line begins with, as a small one, or 0.
fn first(line: &[u8]) -> u8 {
    line.first().map_or(0, u8::to_ascii_lowercase)
}

/// The number on a line, as `atoi` has it, or nothing if there is something else on it. There may
/// be one point, and nothing at all is 0.
fn number(line: &[u8]) -> Option<i32> {
    let points = line.iter().filter(|b| **b == b'.').count();
    if points > 1 || !line.iter().all(|b| b.is_ascii_digit() || *b == b'.') {
        return None;
    }
    let digits = line.iter().take_while(|b| **b != b'.');
    let add = |number: i64, digit: &u8| {
        number
            .saturating_mul(10)
            .saturating_add((digit - b'0').into())
    };
    // The C library cuts what is too large in two steps: to 64 bits, and those to 32.
    #[allow(clippy::cast_possible_truncation)]
    Some(digits.fold(0, add) as i32)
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
    Ends,
}

/// A line of somebody who writes. Pages that they have not read to the end get it first.
pub(super) fn write(
    editor: &mut Editor,
    reading: Option<Pager>,
    line: &[u8],
    reader: Reader,
    answer: &mut Answer,
    outside: &mut impl Outside,
) -> Written {
    let pages = |text, answer: &mut Answer| {
        let (page, more) = Pager::show(text, reader);
        answer.say(page);
        Written::On(more)
    };
    if let Some(pager) = reading {
        return Written::On(pager.line(line, reader, answer));
    }
    match editor.line(line) {
        Edited::Goes => Written::On(None),
        Edited::Told(text) => {
            answer.say(text);
            Written::On(None)
        }
        Edited::Pages(text) => pages(text, answer),
        Edited::Help(topic) => {
            answer.say("\n\r");
            match outside.help(&topic) {
                Help::Long(text) => pages(text, answer),
                Help::Short(text) => {
                    answer.say(text);
                    Written::On(None)
                }
            }
        }
        Edited::Done(text) => {
            if let Some(text) = text {
                answer.say(text);
            }
            Written::Ends
        }
    }
}
