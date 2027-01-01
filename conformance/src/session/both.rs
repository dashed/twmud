//! The same connections to the C++ server and to `game::session`: what each client receives, what
//! its connection is in the middle of, who controls which body, and what the saves have.
//!
//! [`World`] stands in for the saves and the world in this comparison. The C++ server answers
//! what they alone decide. Their replies are represented by [`WORLD`].

use std::collections::{BTreeMap, VecDeque};

use game::boards::Ended;
use game::calendar::UnixTime;
use game::channels::log;
use game::commands::{Typed, TypedLine, Typing};
use game::player;
use game::random::{Chances, Random};
use game::save::{self, InFile, Writable};
use game::session::{
    Account, Addresses, At, Back, CannotLoad, Change, Door, Entry, Hash, Heard, Help, Id, Load,
    Name, Newcomer, Newcomers, NotRenamed, Outside, Password, Prompt, Reader, Returning, Room,
    Salt, Seat, Sent, Sessions, Site, Standing, Surface, Unreadable, Verdict, Waiting,
};
use game::world::flags::PlayerFlags;
use game::world::live;
use game::world::number::{ItemNumber, RoomNumber};
use game::world::template::Notice;

use super::{Client, Game, Seen, hex, unhex};
use crate::world;

/// While a callback runs, the connection and body are hidden. Even a god who spells
/// the same name differently cannot load a second copy.
pub fn assert_reserved(sessions: &mut Sessions, body: &Name) {
    assert_eq!(sessions.controller(body), None, "{body:?} already visible");
    let listed = sessions.bodies();
    let hidden = listed.iter().all(|(name, _)| *name != body);
    assert!(hidden, "{body:?} already visible in {listed:?}");
    let refused = CannotLoad::IsInTheWorld;
    assert_eq!(sessions.may_load(body), Err(refused), "{body:?}");
    let same = Name::saved(body.as_bytes().to_ascii_uppercase());
    assert_eq!(sessions.load(same).unwrap_err(), refused, "{body:?}");
}

/// What the server asks somebody who has more pages to read.
pub const NEXT_PAGE: &str = "*** Press return to continue / Any other key to exit ***";

/// Any text of the world, or none.
pub const WORLD: &[u8] = b"\x01the world\x02";

/// The time in the C++ server as it starts.
const START: i64 = 1_000_000_000;
/// An hour of the game, in seconds. Who has rented a room heals for each.
const HOUR: i64 = 75;

/// What two texts of the world say of what the login has told it.
const RECOVERED: &str = "You recovered while you rested.";
/// What somebody reads whose save was made in the game, and not as they left it.
const AUTO_RENT: &str = "Char reconnecting after auto-rent";
const LINK_LOST: [&str; 2] = [" has lost his link.", " has lost her link."];
const TAKEN_OVER: &str = "'s body has been taken over by a new spirit!";

/// What `do_help` says if it has no topic to show.
const NO_HELP: [&[u8]; 2] = [b"No help available.\n\r", b"\r\nNo help on that topic.\r\n"];

// structs.h
pub const COMPACT: u64 = 1 << 2;
pub const CONTINUOUS: u64 = 1 << 1;
pub const COLOR: u64 = 1 << 12;
pub const DENIED: u64 = 1 << 25;

struct Save {
    account: Account,
    /// If nothing but the first save has been made.
    first: Option<Writable>,
    /// Their player has changed it at the menu.
    is_changed: bool,
    readable: bool,
    /// Somebody has copied the save of another character over it.
    copied: bool,
    /// Since when they are away, and whether they are hurt, as the C++ server has it.
    rests: Option<(i64, bool)>,
}

impl Save {
    /// A player walking in and one called in by a god arrive by the same name.
    fn arriving(&self, file: &Name) -> Account {
        let mut account = self.account.clone();
        if let Some(corrected) = file.replacement_for(account.name.as_bytes()) {
            account.name = corrected;
        }
        account
    }

    fn of(account: Account) -> Save {
        Save {
            account,
            first: None,
            is_changed: false,
            readable: true,
            copied: false,
            rests: None,
        }
    }
}

struct Body {
    account: Account,
    flags: u64,
    /// The room that they come into, until it has been compared.
    starts: Option<Room>,
    /// How many came before.
    came: usize,
}

/// What the C++ server knows, and what the saves should have.
#[derive(Default)]
struct Facts {
    pages: Option<live::World>,
    papers: BTreeMap<Id, live::ItemId>,
    written: Option<Vec<u8>>,
    saves: BTreeMap<Name, Save>,
    bodies: BTreeMap<Name, Body>,
    /// How long it is since the server started.
    later: i64,
    /// Who has come into the world in this pulse, where they were before, and whether they have
    /// recovered on the way, if that is known.
    entered: Vec<(Name, Room, Option<bool>)>,
    /// Whose body nobody controls any more since this pulse or the last, and whether somebody has
    /// taken it over.
    left_alone: [Vec<(Name, bool)>; 2],
    /// What else has come up in this pulse.
    events: Vec<&'static str>,
    /// How many bodies have come into the world.
    came: usize,
    /// What `trackchar.list` says of each now, and who was in the world when it was last read.
    /// Only the C++ server knows their things, and when they are saved.
    listed: BTreeMap<Name, Standing>,
    were_there: Vec<Name>,
}

struct World<'a> {
    game: &'a mut Game,
    facts: &'a mut Facts,
    /// Of the line that is being answered.
    random: Option<Stream>,
}

impl<'a> World<'a> {
    fn new(game: &'a mut Game, facts: &'a mut Facts) -> World<'a> {
        World {
            game,
            facts,
            random: None,
        }
    }
}

/// The message of the day, that of the gods, and the story that the menu offers.
fn texts(game: &mut Game) -> [Vec<u8>; 3] {
    let texts = game.ask("texts").into_iter();
    let texts = texts.map(|line| unhex(line.split_once(' ').unwrap().1));
    texts.collect::<Vec<_>>().try_into().unwrap()
}

fn reader(flags: u64) -> Reader {
    player::reader(PlayerFlags(flags))
}

impl World<'_> {
    fn yes(&mut self, question: &str) -> bool {
        self.game.ask(question) == ["1"]
    }

    /// Another body is in the world. This is its number.
    fn comes(&mut self) -> usize {
        self.facts.came += 1;
        self.facts.came
    }

    /// The save has what the body has.
    fn save(&mut self, name: &Name) {
        let mut account = self.facts.bodies[name].account.clone();
        account.room = Room::AUTO_SAVED;
        self.facts.saves.insert(name.clone(), Save::of(account));
    }
}

fn plain(name: &Name) -> String {
    String::from_utf8(name.as_bytes().to_vec()).unwrap()
}

impl Chances for World<'_> {
    fn random(&mut self) -> &mut impl Random {
        self.random.as_mut().expect("only an answer needs chance")
    }
}

impl Outside for World<'_> {
    fn current_text(&self, on: &Surface) -> Option<&[u8]> {
        on.text(self.facts.pages.as_ref()?)
    }

    fn keeps_text(&mut self, _: &Name, on: &Surface, text: Vec<u8>) -> bool {
        let pages = self.facts.pages.as_mut().expect("writing on paper");
        assert!(on.put(pages, None, text));
        self.facts.written = Some(on.text(pages).unwrap().to_vec());
        true
    }

    fn load(&mut self, _: &mut Sessions, name: &Name) -> Load {
        match self.facts.saves.get(name) {
            None => Load::Nobody,
            Some(save) if !save.readable => Load::Unreadable,
            Some(save) => {
                if save.copied {
                    self.facts.events.push("the save of somebody else");
                }
                Load::Found(save.account.clone())
            }
        }
    }

    fn create(&mut self, _: &mut Sessions, newcomer: &Newcomer, host: &[u8]) {
        let first = player::first(newcomer, host, self.now());
        let account = player::account(first.save());
        let save = Save {
            first: Some(first),
            ..Save::of(account)
        };
        self.facts.saves.insert(newcomer.name.clone(), save);
    }

    fn change(&mut self, _: &mut Sessions, name: &Name, change: Change<'_>) -> Result<(), InFile> {
        let Some(save) = self.facts.saves.get_mut(name).filter(|save| save.readable) else {
            return Err(InFile::Last);
        };
        match change {
            Change::Password(hash) => save.account.password = Password::Hash(hash.clone()),
            Change::Description(text) => save.account.description = Some(text.to_vec()),
        }
        save.first = save.first.take().map(|first| {
            let nobody_plays = live::World::new(world::small(""));
            let changed = player::away::change(&nobody_plays, first, change);
            let bytes = changed.expect("they do not play").to_bytes().unwrap();
            save::read(&bytes).unwrap().exact().unwrap()
        });
        save.is_changed = true;
        if save.copied {
            save.account.name = name.clone();
            save.copied = false;
        }
        Ok(())
    }

    fn delete(&mut self, _: &mut Sessions, account: &Account) {
        self.facts.saves.remove(&account.name);
    }

    fn crypt(&mut self, typed: &[u8], salt: Salt) -> Option<Hash> {
        Hash::of(&self.game.crypt(typed, salt.as_bytes()))
    }

    fn now(&mut self) -> UnixTime {
        UnixTime(START + self.facts.later)
    }

    fn is_monster(&mut self, name: &Name) -> bool {
        self.yes(&format!("monster {}", plain(name)))
    }

    fn is_room(&mut self, room: Room) -> bool {
        self.yes(&format!("room {}", room.0))
    }

    fn help(&mut self, _: &mut Sessions, topic: &[u8]) -> Help {
        self.facts.events.push("asks for help while writing");
        let text = self.game.help(topic);
        if NO_HELP.contains(&&text[..]) {
            Help::Short(text)
        } else {
            Help::Long(text)
        }
    }

    fn reader(&mut self, body: &Name) -> Reader {
        reader(self.facts.bodies[body].flags)
    }

    fn enter(&mut self, sessions: &mut Sessions, entry: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        let name = entry.arrival.body();
        assert_reserved(sessions, name);
        let save = &self.facts.saves[name];
        let mut account = save.arriving(name);
        let rested = entry.from.is_one();
        let recovers = save.rests.map(|(since, hurt)| {
            let could = hurt && START + self.facts.later - since >= HOUR;
            if could {
                self.facts.events.push(if rested {
                    "recovers in a rented room"
                } else {
                    "does not recover at the menu"
                });
            }
            could && rested
        });
        self.facts
            .entered
            .push((name.clone(), entry.from, recovers));
        account.host = Some(entry.host.to_vec());
        // do_start in act.wizard.c moves them.
        let beginner = account.level == 0;
        let body = Body {
            account,
            flags: 0,
            starts: (!beginner).then_some(entry.room),
            came: self.comes(),
        };
        let old = self.facts.bodies.insert(name.clone(), body);
        assert!(old.is_none(), "{name:?} is in the world twice");
        self.save(name);
        Ok(WORLD.to_vec())
    }

    fn is_denied(&mut self, body: &Name) -> bool {
        self.facts.bodies[body].flags & DENIED != 0
    }

    fn lost_link(&mut self, sessions: &mut Sessions, seat: &Seat, taken_over: bool) {
        let body = seat.body();
        assert_reserved(sessions, body);
        self.facts.left_alone[0].push((body.clone(), taken_over));
        self.save(body);
    }

    fn left_the_menu(&mut self, _: &mut Sessions, _: &Name) {}

    fn written(&mut self, _: Notice, _: Vec<u8>) {
        panic!("no god writes for everybody here");
    }

    fn today(&mut self, for_gods: bool) -> Vec<u8> {
        let [today, of_the_gods, _] = texts(self.game);
        if for_gods { of_the_gods } else { today }
    }

    fn posted(&mut self, _: &mut Sessions, _: Ended) -> Option<Vec<u8>> {
        panic!("nobody writes on a board here")
    }

    // `stories::gods_read_of_the_log_what_they_want` compares it.
    fn logs(&mut self, _: &mut Sessions, _: log::Entry<'_>) {}

    fn back(&mut self, sessions: &mut Sessions, seat: &Seat, from: Returning<'_>) -> Back {
        assert_reserved(sessions, seat.body());
        let body = self.facts.bodies.get_mut(seat.body()).unwrap();
        // A god may have pages waiting.
        let told = if body.account.trust > 0 { WORLD } else { b"" };
        Back {
            told: told.to_vec(),
            host: body.account.host.replace(from.host.to_vec()),
            entered: Vec::new(),
        }
    }

    fn saved_standing(&mut self, _: &mut Sessions, name: &Name) -> Option<Standing> {
        let save = self.facts.saves.get(name).filter(|save| save.readable)?;
        let mut standing = self.facts.listed.get(name).cloned().unwrap_or_default();
        standing.host = save.account.host.clone().unwrap_or_default();
        Some(standing)
    }

    fn weekday_hour(&mut self, time: UnixTime) -> Option<(u8, u8)> {
        machine::weekday_hour(time.0)
    }

    fn ctime(&mut self, time: UnixTime) -> Vec<u8> {
        machine::ctime(time.0)
    }

    fn standing(&mut self, body: &Name) -> Standing {
        let mut standing = self.facts.listed.get(body).cloned().unwrap_or_default();
        let host = &self.facts.bodies[body].account.host;
        standing.host = host.clone().unwrap_or_default();
        standing
    }

    fn newest_first(&mut self, players: &mut Vec<Name>) {
        players.sort_by_key(|name| std::cmp::Reverse(self.facts.bodies[name].came));
    }
}

/// Who is in a `trackchar.list`.
fn listed(file: &[u8]) -> BTreeMap<Name, Standing> {
    let lines = String::from_utf8_lossy(file).into_owned();
    let lines = lines
        .lines()
        .filter(|line| !line.starts_with(['-', '*', '$']));
    let of = |line: &str| {
        let words: Vec<&str> = line.split(' ').collect();
        let [name, level, things, last_on, host] = words[..] else {
            panic!("{line:?} is in trackchar.list");
        };
        let standing = Standing {
            level: level.parse().unwrap(),
            things: things.parse().unwrap(),
            last_on: Some(last_on.parse().unwrap())
                .filter(|time| *time > 0)
                .map(UnixTime),
            host: host.into(),
        };
        (Name::saved(name.into()), standing)
    };
    lines.map(of).collect()
}

/// The generator of drive/session.c.
struct Stream(u64);

impl Stream {
    fn new(seed: u64, client: u32, line: u64) -> Stream {
        let client = u64::from(client).wrapping_mul(1_000_003);
        Stream(seed.wrapping_add(client).wrapping_add(line * 7919))
    }
}

impl Random for Stream {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        let state = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = state.wrapping_add(1_442_695_040_888_963_407);
        let drawn = i64::try_from(self.0 >> 33).unwrap() % i64::from(to - from + 1);
        i32::try_from(drawn).unwrap() + from
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        panic!("the login draws from {from} to {to} from the other generator")
    }
}

/// A client as this side sees it.
struct Line {
    id: Id,
    host: String,
    /// Sent since the last pulse.
    new: Vec<u8>,
    typing: Typing,
    /// The client has just said that it speaks GMCP.
    speaks: bool,
    /// Read, and not carried out.
    typed: VecDeque<TypedLine>,
    hung_up: bool,
    /// How many lines the login has answered.
    answered: u64,
}

/// What a client is sent in one pulse.
#[derive(Default)]
struct Wire {
    waits: Waiting,
    typed: bool,
}

/// A line that was carried out, or not, because its connection is gone.
pub struct Step {
    pub client: u32,
    pub line: Vec<u8>,
    pub before: Option<At>,
    pub after: Option<At>,
}

pub struct Both {
    pub game: Game,
    seed: u64,
    sessions: Sessions,
    facts: Facts,
    /// `trackchar.list` as `sessions` last wanted it.
    addresses: Vec<u8>,
    clients: BTreeMap<u32, Line>,
    wires: BTreeMap<u32, Wire>,
    sites: Vec<String>,
    /// Somebody new who is let in in the next pulse, with the greeting.
    comes: Option<(u32, String, Vec<u8>)>,
    /// In this pulse the world may have told anybody anything.
    noise: bool,
    /// What was done in the last pulse.
    pub steps: Vec<Step>,
    /// What has happened, for whoever has to find out why the two differ.
    log: Vec<String>,
    /// What the C++ server has answered to the last pulse.
    pub seen: Seen,
    /// What gods have done in the last pulse.
    pub by_gods: Vec<&'static str>,
    /// The text of whoever has written a line of one in this pulse.
    texts: Vec<(u32, Vec<u8>)>,
}

/// `CON_` in `structs.h`. Two of them mean that the next line ends the connection.
fn numbers(at: At) -> &'static [u8] {
    match at {
        At::Playing => &[0],
        At::Name => &[1],
        At::NewName => &[2],
        At::Password => &[3],
        At::NewPassword => &[4],
        At::Retype => &[5],
        At::Sex => &[6],
        At::News => &[7],
        At::Menu => &[8],
        At::Describing => &[9],
        At::Class => &[10],
        At::ChangePassword => &[12],
        At::RetypeChange => &[13],
        At::Race => &[15],
        At::Approval => &[17],
        At::City => &[18],
        At::Behavior => &[21],
        At::TakeOver => &[32],
        At::Deleting => &[33],
        At::Refused => &[14, 26],
    }
}

/// Whether `got` is `expected`, in which each [`WORLD`] can be anything.
fn fits(expected: &[u8], got: &[u8]) -> bool {
    let at = |text: &[u8], part: &[u8]| text.windows(part.len()).position(|w| w == part);
    let Some(first) = at(expected, WORLD) else {
        return expected == got;
    };
    let (start, mut rest) = (&expected[..first], &expected[first + WORLD.len()..]);
    let Some(mut got) = got.strip_prefix(start) else {
        return false;
    };
    while let Some(next) = at(rest, WORLD) {
        if next > 0 {
            let Some(found) = at(got, &rest[..next]) else {
                return false;
            };
            got = &got[found + next..];
        }
        rest = &rest[next + WORLD.len()..];
    }
    got.ends_with(rest)
}

impl Both {
    pub fn new(mut game: Game) -> Both {
        let [.., story] = texts(&mut game);
        let mut both = Both {
            game,
            seed: 0,
            sessions: Sessions::new(Both::open(), story, Addresses::default()),
            facts: Facts::default(),
            addresses: Vec::new(),
            clients: BTreeMap::new(),
            wires: BTreeMap::new(),
            sites: Vec::new(),
            comes: None,
            noise: false,
            steps: Vec::new(),
            log: Vec::new(),
            seen: Seen::default(),
            by_gods: Vec::new(),
            texts: Vec::new(),
        };
        both.start_again(0);
        both
    }

    fn open() -> Door {
        Door {
            locked: false,
            lawful: false,
            newcomers: Newcomers::Welcome,
            nobody_yet: false,
            passwords: true,
        }
    }

    pub fn start_again(&mut self, seed: u64) {
        self.game.start_again(seed);
        self.seed = seed;
        self.facts = Facts::default();
        self.addresses.clear();
        self.sites.clear();
        self.log.clear();
        self.nobody_is_connected();
    }

    fn nobody_is_connected(&mut self) {
        self.facts = Facts {
            saves: std::mem::take(&mut self.facts.saves),
            later: self.facts.later,
            ..Facts::default()
        };
        self.sessions_are_new(Both::open());
        self.clients.clear();
        self.wires.clear();
        self.comes = None;
        self.noise = false;
        self.steps.clear();
        self.seen = Seen::default();
    }

    /// The server is gone at once, and one like it starts with the saves that there are.
    pub fn crash(&mut self) {
        self.log.push("the server crashes".to_owned());
        self.game.crash();
        self.game.ask(&format!("clock {}", self.facts.later));
        self.nobody_is_connected();
    }

    /// The list of who comes from the same address is this one when both start again, which they do now.
    pub fn starts_with_list(&mut self, list: &str) {
        self.log.push(format!("the list is\n{list}"));
        std::fs::write(self.game.lib().join("trackchar.list"), list).unwrap();
        self.addresses = list.into();
        self.crash();
    }

    /// The server has started like this. Nobody is connected yet.
    pub fn starts_with(&mut self, door: Door) {
        assert!(self.clients.is_empty() && self.comes.is_none());
        let newcomers = match door.newcomers {
            Newcomers::Welcome => 0,
            Newcomers::Asked => 1,
            Newcomers::Refused => -1,
        };
        self.log.push(format!("{door:?}"));
        for (what, value) in [
            ("locked", door.locked.into()),
            ("lawful", door.lawful.into()),
            ("newcomers", newcomers),
            ("players", i32::from(!door.nobody_yet)),
            ("passwords", door.passwords.into()),
        ] {
            self.game.ask(&format!("door {what} {value}"));
        }
        self.sessions_are_new(door);
    }

    /// The server has just read the list of who comes from the same address.
    fn sessions_are_new(&mut self, door: Door) {
        let [.., story] = texts(&mut self.game);
        self.facts.listed = listed(&self.their_addresses());
        let mut world = World::new(&mut self.game, &mut self.facts);
        self.sessions = Sessions::new(door, story, Addresses::default());
        self.sessions.read_addresses(&self.addresses, &mut world);
    }

    fn their_addresses(&self) -> Vec<u8> {
        std::fs::read(self.game.lib().join("trackchar.list")).unwrap_or_default()
    }

    /// Both have the same groups of players who come from the same address, down to the order.
    fn compare_addresses(&mut self) {
        let theirs = self.their_addresses();
        let there: Vec<Name> = self.facts.bodies.keys().cloned().collect();
        let were_there = std::mem::replace(&mut self.facts.were_there, there);
        let now = listed(&theirs);
        // Whoever is in the game is saved when the server likes to.
        for (name, standing) in &now {
            let is_there = self.facts.bodies.contains_key(name) || were_there.contains(name);
            if is_there && self.facts.listed.get(name) != Some(standing) {
                self.sessions.was_saved(name, standing.clone());
            }
        }
        self.facts.listed = now;
        if let Some(file) = self.sessions.unsaved_addresses() {
            self.addresses.clone_from(&file.file);
            self.sessions.addresses_were_saved(file);
        }
        let [theirs, ours] = [&theirs, &self.addresses].map(|file| String::from_utf8_lossy(file));
        assert_eq!(
            theirs,
            ours,
            "{}\n\nthe list in C++ and in Rust",
            self.story()
        );
    }

    pub fn door(&self) -> Door {
        self.sessions.door()
    }

    /// `wizlock`.
    pub fn lock(&mut self, locked: bool) {
        self.log.push(format!("wizlock: {locked}"));
        self.game.ask(&format!("door locked {}", i32::from(locked)));
        self.sessions.lock(locked);
    }

    /// `authorize all`, by a god who is nowhere.
    pub fn authorize_all(&mut self, newcomers: Newcomers) {
        let what = match newcomers {
            Newcomers::Welcome => "yes",
            Newcomers::Asked => "ask",
            Newcomers::Refused => "no",
        };
        self.log.push(format!("authorize all {what}"));
        // Gods read of it.
        self.noise = true;
        self.game.ask(&format!("authorize {what}"));
        let sent = self.sessions.authorize_all(newcomers);
        self.sent(sent);
    }

    /// Advance both clocks to the first second of the requested local hour
    /// that has not gone by. The local offset can include part of an hour.
    pub fn until(&mut self, day: u8, hour: u8) {
        let now = START + self.facts.later;
        let wanted = |n| machine::weekday_hour(now + n) == Some((day, hour));
        let in_hour = (0..=8 * 24)
            .map(|n| n * 3600)
            .find(|&n| wanted(n))
            .expect("a local hour in the coming week");
        let from = (in_hour - 3599).max(0);
        self.wait((from..=in_hour).find(|&n| wanted(n)).unwrap());
    }

    /// So much time goes by, in which nothing happens.
    pub fn wait(&mut self, seconds: i64) {
        self.log.push(format!("{seconds} seconds go by"));
        self.game.ask(&format!("clock {seconds}"));
        self.facts.later += seconds;
    }

    pub fn hurt(&mut self, name: &Name) {
        self.log.push(format!("{} is hurt", plain(name)));
        self.game.ask(&format!("set {} hit 1", plain(name)));
    }

    /// Whether a god lets them not delete the character.
    pub fn protect(&mut self, name: &Name, protected: bool) {
        self.log
            .push(format!("{} is protected: {protected}", plain(name)));
        let value = i32::from(protected);
        self.game
            .ask(&format!("set {} protected {value}", plain(name)));
        let body = self.facts.bodies.get_mut(name).unwrap();
        body.account.protected = protected;
    }

    /// Nobody makes a character from here any more (`BAN_NEW`).
    pub fn ban(&mut self, site: &str) {
        self.log.push(format!("{site} is banned"));
        self.game.ask(&format!("ban {site} 2"));
        self.sites.push(site.to_owned());
    }

    /// Somebody new, after the next pulse.
    pub fn connect(&mut self, host: &str) -> u32 {
        if self.comes.is_some() {
            self.pulse();
        }
        let (client, greeting) = self.game.connect(host);
        self.log.push(format!("{client} comes from {host}"));
        self.comes = Some((client, host.to_owned(), greeting));
        client
    }

    /// This client sends a line. Each pulse carries out one.
    pub fn send(&mut self, client: u32, line: &[u8]) {
        assert!(!line.contains(&b'\n'));
        self.game
            .ask(&format!("send {client} {}", hex(&[line, b"\n"].concat())));
        if let Some(line_of) = self.clients.get_mut(&client).filter(|c| !c.hung_up) {
            line_of.new.extend([line, b"\n"].concat());
        }
    }

    pub fn speaks_gmcp(&mut self, client: u32) {
        self.log.push(format!("{client} speaks GMCP"));
        self.game.ask(&format!("send {client} fffdc9"));
        if let Some(client) = self.clients.get_mut(&client) {
            client.speaks = true;
        }
    }

    pub fn hang_up(&mut self, client: u32) {
        self.log.push(format!("{client} hangs up"));
        self.game.ask(&format!("hangup {client}"));
        if let Some(client) = self.clients.get_mut(&client) {
            client.hung_up = true;
        }
    }

    pub fn at(&self, client: u32) -> Option<At> {
        self.sessions.at(self.clients.get(&client)?.id)
    }

    /// Whether something that this client has sent still waits.
    pub fn waits(&self, client: u32) -> bool {
        let line = self.clients.get(&client);
        line.is_some_and(|line| !line.new.is_empty() || !line.typed.is_empty())
    }

    pub fn clients(&self) -> Vec<u32> {
        let there = self.clients.iter().filter(|(_, client)| !client.hung_up);
        there.map(|(number, _)| *number).collect()
    }

    pub fn bodies(&self) -> Vec<Name> {
        self.facts.bodies.keys().cloned().collect()
    }

    /// What the save of the C++ server has: see [`Game::saved`].
    pub fn saved(&mut self, name: &str) -> BTreeMap<String, String> {
        self.game.saved(name)
    }

    pub fn has_save(&self, name: &str) -> bool {
        let name = Name::saved(name.as_bytes().to_vec());
        self.facts.saves.contains_key(&name)
    }

    fn number(&self, id: Id) -> u32 {
        let mut clients = self.clients.iter();
        *clients.find(|(_, client)| client.id == id).unwrap().0
    }

    fn sent(&mut self, sent: impl IntoIterator<Item = Sent>) {
        for sent in sent {
            let wire = self.wires.entry(self.number(sent.to)).or_default();
            wire.waits.add(sent);
        }
    }

    /// The character leaves the world, but the connection stays.
    fn leaves(&mut self, name: &Name) {
        let Body { mut account, .. } = self.facts.bodies.remove(name).unwrap();
        // They are saved as they leave, and may have a room there now.
        let save = self.facts.saves.get_mut(name).filter(|save| save.readable);
        if let Some(save) = save {
            let theirs = self.game.saved(&plain(name));
            if !theirs.is_empty() {
                of_the_world(save, &theirs);
                account.room = save.account.room;
            }
        }
        let mut world = World::new(&mut self.game, &mut self.facts);
        let sent = self.sessions.left_the_world(account, &mut world);
        if sent.is_some() {
            assert_eq!(self.sessions.may_load(name), Err(CannotLoad::IsAtTheMenu));
        }
        self.sent(sent);
    }

    /// The list has of somebody who has just quit or rented a room what is in their save. It keeps
    /// that when they die the next time.
    fn saved_on_leaving(&mut self, name: &Name) {
        let file = self.game.world.save_path(&plain(name).to_lowercase());
        let file = std::fs::read(file).unwrap();
        let file = save::read(&file).expect("the C++ server reads it, too");
        let ours = player::standing(file.save());
        if let Some(listed) = self.facts.listed.get(name) {
            assert_eq!(ours, *listed, "{}\n\n{name:?}", self.story());
        }
        // As in game::presence::leaves. The name on this save need not be the one
        // that was playing at the last pulse, and the body is already gone.
        self.sessions.was_saved(name, ours);
    }

    /// The character dies, or a god takes them out of the world. The dead do not always leave it:
    /// a beginner may only find themselves elsewhere.
    pub fn take_out(&mut self, name: &Name, how: &str) {
        self.noise = true;
        self.log.push(format!("{how} {}", plain(name)));
        let seen = self.game.see(&format!("{how} {}", plain(name)));
        // Until then, or where they are now, they may have heard the world.
        if let Some(number) = self.controller(name) {
            let wire = self.wires.entry(number).or_default();
            wire.waits.tell(WORLD);
        }
        if !seen.bodies.iter().any(|body| body.name == plain(name)) {
            self.leaves(name);
        } else if self.game.ask(&format!("floor {}", plain(name))) == ["1"] {
            // They look around there. The server shows each thing on the floor as a text of one page,
            // and whatever they were reading has no next page any more.
            let reader = reader(self.facts.bodies[name].flags);
            let _ = self.sessions.read(name, Vec::new(), reader);
        }
    }

    /// A god who is nowhere gives this player another name, if nobody has it. Whether they did.
    pub fn rename(&mut self, name: &Name, new: &str) -> bool {
        self.log.push(format!("{} is to be {new}", plain(name)));
        let theirs = self.game.ask(&format!("rename {} {new}", plain(name)));
        let ours = self.renames(name, new);
        assert_eq!(theirs, [if ours { "1" } else { "0" }], "{}", self.story());
        if ours {
            // They read that they are saved.
            self.noise = true;
        }
        ours
    }

    fn renames(&mut self, name: &Name, new: &str) -> bool {
        let saves = &mut self.facts.saves;
        let renamed = self.sessions.rename_seat(name, new.as_bytes(), |old, new| {
            if saves.contains_key(new) {
                return Err(NotRenamed::Taken);
            }
            let save = saves.remove(old).ok_or(NotRenamed::Files(()))?;
            saves.insert(new.clone(), save);
            Ok(())
        });
        let Ok(renamed) = renamed else { return false };
        let new = renamed.new_name().clone();
        let mut body = self.facts.bodies.remove(renamed.old()).unwrap();
        body.account.name = new.clone();
        self.facts.bodies.insert(new.clone(), body);
        // Saved at once, so what was in the file is not to be looked at.
        self.facts.saves.remove(&new);
        let mut world = World::new(&mut self.game, &mut self.facts);
        world.save(&new);
        true
    }

    /// The player gets a long text to read.
    pub fn page(&mut self, name: &Name, text: &[u8]) {
        self.log
            .push(format!("{} reads {} bytes", plain(name), text.len()));
        self.game
            .ask(&format!("page {} {}", plain(name), hex(text)));
        let reader = reader(self.facts.bodies[name].flags);
        let sent = self.sessions.read(name, text.to_vec(), reader);
        self.sent(sent);
    }

    pub fn write(&mut self, name: &Name, most: usize) {
        self.log
            .push(format!("{} writes up to {most} bytes", plain(name)));
        self.game.ask(&format!("write {} {most}", plain(name)));
        let Some(to) = self.sessions.controller(name) else {
            return;
        };
        let pages = self
            .facts
            .pages
            .get_or_insert_with(|| live::World::new(world::small("")));
        if let Some(old) = self.facts.papers.remove(&to) {
            let _ = pages.remove_item(old);
        }
        let room = pages.find_room(RoomNumber(1)).unwrap();
        let mut paper = crate::places::blank(ItemNumber::NONE);
        paper.kind = game::world::code::ItemKind::Note.into();
        let id = pages.add_item(paper, live::Place::Room(room)).unwrap();
        self.facts.papers.insert(to, id);
        let mut world = World::new(&mut self.game, &mut self.facts);
        let sent = self
            .sessions
            .write(name, Surface::paper(id), most, &mut world);
        self.sent(sent);
    }

    /// This is in their save as what is kept of the password.
    pub fn rehash(&mut self, name: &Name, bytes: &[u8]) {
        self.log.push(format!(
            "{} has the hash {:?}",
            plain(name),
            String::from_utf8_lossy(bytes)
        ));
        self.game
            .ask(&format!("rehash {} {}", plain(name), hex(bytes)));
        let save = self.facts.saves.get_mut(name).unwrap();
        save.account.password = Password::saved(bytes);
    }

    /// What they write on is gone.
    pub fn tear(&mut self, name: &Name) {
        self.log
            .push(format!("{} has no paper any more", plain(name)));
        self.game.ask(&format!("tear {}", plain(name)));
        let Some(to) = self.sessions.controller(name) else {
            return;
        };
        let replacement = self.facts.papers.remove(&to).map(|id| {
            let pages = self.facts.pages.as_mut().unwrap();
            let sheet = pages.remove_item(id).unwrap();
            let room = pages.find_room(RoomNumber(1)).unwrap();
            // The very same words on another sheet do not keep the old editor open.
            let new = pages.add_item(sheet, live::Place::Room(room)).unwrap();
            assert!(Surface::paper(id).text(pages).is_none());
            new
        });
        let world = World::new(&mut self.game, &mut self.facts);
        let sent = self.sessions.nothing_left(to, &world);
        self.sent(sent);
        if let Some(id) = replacement {
            let _ = self.facts.pages.as_mut().unwrap().remove_item(id);
        }
    }

    /// They are a god from now on, and that is in their save.
    pub fn make_god(&mut self, name: &Name) {
        self.log.push(format!("{} is a god", plain(name)));
        for what in ["trust 9", "level 60"] {
            self.game.ask(&format!("set {} {what}", plain(name)));
        }
        let save = format!("do {} {}", plain(name), hex(b"save"));
        self.game.ask(&save);
        self.noise = true;
        let body = self.facts.bodies.get_mut(name).unwrap();
        (body.account.trust, body.account.level) = (9, 60);
        let mut world = World::new(&mut self.game, &mut self.facts);
        world.save(name);
    }

    /// What the command of a god does to the connections of others, as the world will do it. The
    /// god has read this, unless their client is gone.
    fn obey(&mut self, by: &Name, line: &str, number: u32, seen: &Seen) {
        let there = !self.clients[&number].hung_up;
        let god = there.then(|| &seen.clients[&number]);
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        let named = |name: &str| Name::saved(name.as_bytes().to_vec());
        let reads = |text: &str| {
            if let Some(god) = god {
                assert!(god.text().contains(text), "{line}: {:?}", god.text());
            }
        };
        let mut world = World::new(&mut self.game, &mut self.facts);
        match words[..] {
            ["auth", "all", what] => {
                let sent = self.sessions.authorize_all(match what {
                    "yes" => Newcomers::Welcome,
                    "no" => Newcomers::Refused,
                    _ => Newcomers::Asked,
                });
                self.sent(sent);
            }
            ["auth", "list"] => {
                let line = |(name, host): (&Name, &[u8])| {
                    format!("{:<20}: {}\n", plain(name), String::from_utf8_lossy(host))
                };
                let all: String = self.sessions.waiting().map(line).collect();
                if all.is_empty() {
                    reads("That player was not found.");
                } else {
                    self.by_gods.push("reads who waits");
                    reads(&all);
                }
            }
            ["auth", name, what] => {
                let (verdict, done) = match what {
                    "yes" => (Verdict::Accepted, "accepts somebody"),
                    "no" => (Verdict::Refused, "refuses somebody"),
                    what => (Verdict::Told(what.as_bytes()), "tells somebody who waits"),
                };
                let sent = self.sessions.authorize(&named(name), verdict);
                if sent.is_none() {
                    reads("That player was not found.");
                } else {
                    self.by_gods.push(done);
                }
                self.sent(sent);
            }
            ["deny", name] => {
                let Some(body) = world.facts.bodies.get_mut(&named(name)) else {
                    return;
                };
                body.flags ^= DENIED;
                body.account.denied = body.flags & DENIED != 0;
                if body.account.denied {
                    // Whoever denies themselves, perhaps by a name that they have only now, reads
                    // no more than others do.
                    reads(if named(name) == *by {
                        "You have been Denied Access."
                    } else {
                        "Character Denied."
                    });
                    let word = b"You have been Denied Access. Bye.\n\r";
                    let sent = self.sessions.turn_out(&named(name), word, &mut world);
                    if sent.is_some() {
                        self.by_gods.push("turns somebody out");
                    }
                    self.sent(sent);
                } else {
                    reads("Character UnDenied.");
                }
            }
            ["string", "char", rest] => {
                let Some((name, new)) = rest.split_once(" name ") else {
                    return;
                };
                if self.renames(&named(name), new) {
                    self.by_gods.push("gives somebody another name");
                    reads("You have changed the name of a player.");
                } else {
                    self.by_gods.push("cannot give a name that somebody has");
                    reads("There is already a player by that name.");
                }
            }
            ["find", ..] => {
                let colors = world.reader(by).colors;
                let text = self
                    .sessions
                    .find(&line.as_bytes()[4..], colors, &mut world);
                self.by_gods.push("asks who comes from the same address");
                reads(&String::from_utf8_lossy(&text));
            }
            ["load", "player", name] => {
                let name = named(name);
                match self.sessions.may_load(&name) {
                    Ok(()) => {
                        let Some(save) = world.facts.saves.get(&name) else {
                            return;
                        };
                        if !save.readable {
                            return;
                        }
                        let account = save.arriving(&name);
                        let arrival = self.sessions.load(account.name.clone()).unwrap();
                        let name = arrival.body().clone();
                        self.by_gods.push("loads somebody");
                        let body = Body {
                            account,
                            flags: 0,
                            starts: None,
                            came: world.comes(),
                        };
                        self.facts.bodies.insert(name.clone(), body);
                        // From here on the world makes their save, as if they had played.
                        self.facts.saves.get_mut(&name).unwrap().first = None;
                        for whose in ["his", "her"] {
                            let smoke = format!(
                                "{} waves {whose} hands and out of the smoke steps {}!",
                                plain(by),
                                plain(&name)
                            );
                            self.notice(number, seen, &smoke);
                        }
                    }
                    Err(CannotLoad::IsInTheWorld) => {
                        reads("They're already playing.");
                        // Between pages, this is part of the text, in the order of the commands.
                        if let Some(client) = self.controller(&name) {
                            self.wires
                                .entry(client)
                                .or_default()
                                .waits
                                .tell(b"You feel a cold chill up your spine.\n\r");
                        }
                    }
                    Err(CannotLoad::IsAtTheMenu) => {
                        self.by_gods.push("cannot load somebody at the menu");
                        reads("They're at the menu.");
                    }
                }
            }
            _ => (),
        }
    }

    pub fn controlled(&self, name: &Name) -> bool {
        self.controller(name).is_some()
    }

    /// The client that plays them.
    pub fn controller(&self, name: &Name) -> Option<u32> {
        self.sessions.controller(name).map(|id| self.number(id))
    }

    /// `PLR_` in `structs.h`, of a body.
    pub fn set_flags(&mut self, name: &Name, flags: u64) {
        self.log
            .push(format!("{} has the flags {flags:#x}", plain(name)));
        self.game.ask(&format!("set {} flags {flags}", plain(name)));
        let body = self.facts.bodies.get_mut(name).unwrap();
        body.flags = flags;
        body.account.denied = flags & DENIED != 0;
        body.account.reader = reader(flags);
    }

    /// The save of this character cannot be read any more, if it has one and is not in the world,
    /// which would soon save it again.
    pub fn spoil(&mut self, name: &str) {
        let known = Name::saved(name.as_bytes().to_vec());
        if self.facts.bodies.contains_key(&known) {
            return;
        }
        if let Some(save) = self.facts.saves.get_mut(&known) {
            save.readable = false;
            self.log.push(format!("the save of {name} is damaged"));
            self.game.ask(&format!("spoil {name}"));
        }
    }

    /// The save of `name` is that of `other` now, if both have one and `name` is not in the world.
    pub fn mix_up(&mut self, name: &str, other: &str) {
        let [known, other_is] = [name, other].map(|name| Name::saved(name.as_bytes().to_vec()));
        let save = self.facts.saves.get(&other_is);
        let Some(other_has) = save.filter(|save| save.readable) else {
            return;
        };
        let copy = Save {
            copied: true,
            rests: other_has.rests,
            ..Save::of(other_has.account.clone())
        };
        if known == other_is || self.facts.bodies.contains_key(&known) {
            return;
        }
        if let Some(save) = self.facts.saves.get_mut(&known) {
            *save = copy;
            self.log
                .push(format!("the save of {name} is that of {other}"));
            self.game.ask(&format!("copy {other} {name}"));
        }
    }

    /// One pulse on both sides, and what came of it is the same.
    ///
    /// # Panics
    ///
    /// If it is not.
    pub fn pulse(&mut self) {
        self.goes_by("pulse");
    }

    /// The pulse in which an hour of the game begins.
    pub fn hour(&mut self) {
        self.log.push("an hour begins".to_owned());
        self.noise = true;
        self.goes_by("hour");
        // The world says some of it after the texts of this pulse are gone.
        self.noise = true;
    }

    /// They are in this room now.
    pub fn place(&mut self, name: &Name, room: i64) {
        self.log.push(format!("{} is in {room}", plain(name)));
        self.game.ask(&format!("place {} {room}", plain(name)));
    }

    fn goes_by(&mut self, pulse: &str) {
        let seen = self.game.see(pulse);
        let now = listed(&self.their_addresses());
        let before_this = std::mem::replace(&mut self.facts.listed, now);
        let known: Vec<u32> = self.clients.keys().rev().copied().collect();
        let mut newest = None;
        if let Some((number, host, greeting)) = self.comes.take() {
            let sent = self.sessions.connect(host.clone().into_bytes(), &greeting);
            let line = Line {
                id: sent.to,
                host,
                new: Vec::new(),
                typing: Typing::default(),
                speaks: false,
                typed: VecDeque::new(),
                hung_up: false,
                answered: 0,
            };
            self.clients.insert(number, line);
            self.sent([sent]);
            newest = Some(number);
        }
        self.steps.clear();
        self.by_gods.clear();
        self.facts.events.clear();
        // Input, and then a line of each, the newest connection first.
        for number in &known {
            let client = self.clients.get_mut(number).unwrap();
            if std::mem::take(&mut client.speaks) {
                let terminal = self.sessions.terminal(client.id).unwrap();
                let mut link = game::client::Client::new();
                let input = link.hears_from_terminal(terminal, vec![255, 253, 201]);
                assert!(link.unread().is_empty(), "unexpected GMCP reply");
                assert!(input.is_empty());
                assert!(terminal.enabled());
            }
            if client.new.is_empty() && client.hung_up {
                self.lose(*number, &seen);
            } else {
                let room = client.typing.room().min(client.new.len());
                for typed in client.typing.receive(&client.new[..room]) {
                    let Typed::Line(line) = typed else {
                        panic!("{typed:?} is not for this test")
                    };
                    client.typed.push_back(line);
                }
                client.new.drain(..room);
            }
        }
        for number in &known {
            self.carry_out(*number, &seen);
        }
        // A client that is gone takes no text, and that ends it too. Who has had their text by then
        // reads of it in the next pulse.
        let before = std::mem::take(&mut self.noise);
        for number in &known {
            if self.clients[number].hung_up && seen.clients[number].state.is_none() {
                self.lose(*number, &seen);
            }
        }
        let still = self.noise;
        self.noise = before || still;
        // Somebody new gets their first text in the next pulse.
        let later = newest.and_then(|number| self.wires.remove_entry(&number));
        self.compare(&seen);
        self.compare_told(&seen);
        self.facts.listed = before_this;
        self.compare_addresses();
        for (client, text) in std::mem::take(&mut self.texts) {
            let theirs = self.game.ask(&format!("written {client}"));
            let ours = format!("text {}", hex(&text));
            assert_eq!(theirs, [ours], "{}", self.story());
        }
        self.wires.clear();
        self.wires.extend(later);
        self.noise = still;
        let over = |client: &u32| seen.clients.get(client).is_some_and(|c| c.state.is_none());
        self.clients.retain(|number, _| !over(number));
        self.seen = seen;
    }

    /// Only the world knows who could see or hear this. Between pages the room's
    /// words must follow the first page exactly. A quotation anywhere else in the
    /// book is no reason to put the same words into it a second time.
    fn notice(&mut self, from: u32, seen: &Seen, line: &str) {
        let line = format!("{line}\n\r");
        for (to, wire) in &mut self.wires {
            if *to == from || wire.typed {
                continue;
            }
            let Some(first) = wire.waits.text() else {
                continue;
            };
            let Some(client) = seen.clients.get(to) else {
                continue;
            };
            let after = client
                .got
                .strip_prefix(wire.waits.at_once())
                .and_then(|text| text.strip_prefix(first));
            let Some(after) = after else { continue };
            let Some(name) = self.sessions.body_of(self.clients[to].id) else {
                continue;
            };
            let sees = reader(self.facts.bodies[name].flags).colors;
            let message = game::color::colored(line.as_bytes(), sees);
            if after.starts_with(&message) {
                wire.waits.tell(&message);
            }
        }
    }

    fn lose(&mut self, number: u32, seen: &Seen) {
        let id = self.clients[&number].id;
        if let Some(name) = self.sessions.body_of(id).map(plain) {
            self.noise = true;
            for lost in LINK_LOST {
                self.notice(number, seen, &format!("{name}{lost}"));
            }
        }
        let mut world = World::new(&mut self.game, &mut self.facts);
        self.sessions.lost(id, &mut world);
        self.wires.entry(number).or_default().waits.end();
    }

    fn carry_out(&mut self, number: u32, seen: &Seen) {
        let client = self.clients.get_mut(&number).unwrap();
        let id = client.id;
        let at = self.sessions.at(id);
        let Some(line) = client.typed.pop_front() else {
            return;
        };
        let random = Stream::new(self.seed, number, client.answered);
        if !matches!(at, None | Some(At::Playing | At::Describing)) {
            client.answered += 1;
        }
        let site = if self.sites.iter().any(|site| client.host.contains(site)) {
            Site::NoNewcomers
        } else {
            Site::Open
        };
        let mut world = World {
            random: Some(random),
            ..World::new(&mut self.game, &mut self.facts)
        };
        let heard = self.sessions.line(id, &line, site, &mut world);
        self.wires.entry(number).or_default().typed = true;
        match heard {
            Heard::Done(sent) => {
                if let Some(text) = self.facts.written.take() {
                    let paper = self.facts.papers[&id];
                    let pages = self.facts.pages.as_ref().unwrap();
                    assert_eq!(
                        Surface::paper(paper).text(pages),
                        Some(text.as_slice()),
                        "{}",
                        self.story()
                    );
                    self.texts.push((number, text));
                } else {
                    // Others read that somebody comes or goes.
                    self.noise |= sent.len() > 1 || self.sessions.at(id) == Some(At::Playing);
                    if at != Some(At::Playing)
                        && let Some(name) = self.sessions.body_of(id).map(plain)
                    {
                        if matches!(at, Some(At::Menu | At::City)) {
                            self.notice(number, seen, &format!("{name} has entered the game."));
                            let welcome = format!(
                                "\n\r                $CBThieves World welcomes $Cg{name}$CB to level $Cg1$Cg!"
                            );
                            self.notice(number, seen, &welcome);
                        } else {
                            if at == Some(At::TakeOver) {
                                let change = format!(
                                    "{name} suddenly keels over in pain, surrounded by a white \
                                     aura...\r\n{name}{TAKEN_OVER}"
                                );
                                self.notice(number, seen, &change);
                            }
                            self.notice(number, seen, &format!("{name} has reconnected."));
                        }
                    }
                }
                self.sent(sent);
            }
            Heard::Command(name, _) => {
                self.noise = true;
                let wire = self.wires.entry(number).or_default();
                wire.waits.tell(WORLD);
                if let Some(words) = line.strip_prefix(b"say ") {
                    let words = String::from_utf8_lossy(words);
                    // A colored act resets once before the line ending, too.
                    let said = format!("$Cg{}$CN says $CY'{words}'$CN$CN", plain(&name));
                    self.notice(number, seen, &said);
                }
                if !seen.bodies.iter().any(|body| body.name == plain(&name)) {
                    if line.eq_ignore_ascii_case(b"quit") {
                        let notice = format!("{} has left the game.", plain(&name));
                        self.notice(number, seen, &notice);
                    }
                    self.leaves(&name);
                    self.saved_on_leaving(&name);
                } else if self.facts.bodies[&name].account.trust > 0 {
                    self.obey(&name, &String::from_utf8_lossy(&line), number, seen);
                }
            }
        }
        let after = self.sessions.at(id);
        let shown = String::from_utf8_lossy(&line);
        self.log
            .push(format!("  {number} {at:?}, {shown:?}: {after:?}"));
        self.steps.push(Step {
            client: number,
            line: line.to_vec(),
            before: at,
            after,
        });
    }

    /// The last things that happened.
    pub fn story(&self) -> String {
        let last = self.log.len().saturating_sub(25);
        self.log[last..].join("\n")
    }

    fn compare(&mut self, seen: &Seen) {
        // What the world has made of them.
        for body in &seen.bodies {
            let name = Name::saved(body.name.clone().into_bytes());
            let story = self.story();
            let ours = self.facts.bodies.get_mut(&name);
            let ours = ours.unwrap_or_else(|| {
                panic!("{story}\n\n{body:?} is only in C++: {:?}", seen.clients)
            });
            ours.flags = body.flags;
            ours.account.denied = body.flags & DENIED != 0;
            ours.account.reader = reader(body.flags);
            ours.account.home = Room(body.home);
            ours.account.level = body.level;
            ours.account.trust = body.trust;
            if let Some(room) = ours.starts.take() {
                assert_eq!(
                    room,
                    Room(body.room),
                    "{story}\n\n{name:?} starts there in Rust and C++"
                );
            }
        }
        let mut world = World::new(&mut self.game, &mut self.facts);
        for (number, theirs) in &seen.clients {
            let id = self.clients[number].id;
            let at = self.sessions.at(id);
            let same = match (at, theirs.state) {
                (None, None) => true,
                (Some(at), Some(state)) => numbers(at).contains(&state),
                _ => false,
            };
            assert!(
                same,
                "{}\n\nclient {number}: {at:?} in Rust, {:?} in C++, which says {:?}",
                self.story(),
                theirs.state,
                theirs.text()
            );
            let gone = self.clients[number].hung_up;
            let wire = self.wires.remove(number).unwrap_or_default();
            let prompted = wire.typed || wire.waits.text().is_some();
            let mut expect = |text: Option<Vec<u8>>| {
                let mut expected = wire.waits.at_once().to_vec();
                match text {
                    // The world may have said nothing, and nothing is not framed.
                    Some(text) if text == WORLD => expected.extend(text),
                    Some(text) => {
                        expected.extend(self.sessions.framed(id, wire.typed, text, &mut world));
                    }
                    None => (),
                }
                if prompted && !wire.waits.has_ended() {
                    match self.sessions.prompt(id, &world) {
                        Prompt::Nothing => (),
                        Prompt::Text(text) => expected.extend(text),
                        Prompt::Game(_) => expected.extend(WORLD),
                    }
                }
                expected
            };
            let expected = expect(wire.waits.text().map(<[u8]>::to_vec));
            let mut fine = gone || fits(&expected, &theirs.got);
            if at == Some(At::Playing) && self.noise && !fine {
                // Others are heard too, before what this player is told and after it.
                let told = wire.waits.text();
                let around = expect(told.map(|told| [WORLD, told, WORLD].concat()));
                let around = [WORLD, &around, WORLD].concat();
                fine = expected.is_empty() || fits(&around, &theirs.got);
            }
            // The world may say anything, but whether somebody has pages left is not the world's.
            if !gone && !theirs.got.is_empty() {
                let reads_on = self.sessions.prompt(id, &world) == Prompt::Text(NEXT_PAGE.into());
                fine &= theirs.got.ends_with(NEXT_PAGE.as_bytes()) == reads_on;
            }
            assert!(
                fine,
                "{}\n\nclient {number}, {at:?}:\n   C++ {:?}\n  Rust {:?}",
                self.story(),
                String::from_utf8_lossy(&theirs.got),
                String::from_utf8_lossy(&expected)
            );
        }
        let bodies =
            |all: Vec<(String, Option<u32>)>| -> BTreeMap<_, _> { all.into_iter().collect() };
        let ours = self.sessions.bodies().into_iter();
        let ours = ours.map(|(name, id)| (plain(name), id.map(|id| self.number(id))));
        let theirs = seen.bodies.iter().map(|body| (body.name.clone(), body.by));
        assert_eq!(
            bodies(ours.collect()),
            bodies(theirs.collect()),
            "{}",
            self.story()
        );
    }

    /// What the world has said of what the login tells it: whether somebody has rested, and why
    /// nobody controls a body any more.
    fn compare_told(&mut self, seen: &Seen) {
        for (name, from, recovers) in std::mem::take(&mut self.facts.entered) {
            let theirs = self.controller(&name).map(|client| &seen.clients[&client]);
            let Some(theirs) = theirs else { continue };
            assert!(
                from == Room::AUTO_SAVED || !theirs.text().contains(AUTO_RENT),
                "{}\n\n{name:?} came from {from:?} in Rust, and out of the game in C++",
                self.story()
            );
            let Some(recovers) = recovers else { continue };
            let read = theirs.text().contains(RECOVERED);
            let story = self.story();
            assert!(
                read == recovers || theirs.got.is_empty(),
                "{story}\n\n{name:?} has recovered: {recovers} in Rust, {read} in C++"
            );
        }
        let texts: Vec<String> = seen.clients.values().map(Client::text).collect();
        let known: Vec<Name> = self.facts.saves.keys().cloned().collect();
        for name in known {
            let [his, her] = LINK_LOST;
            for (says, taken_over) in [(his, false), (her, false), (TAKEN_OVER, true)] {
                let says = format!("{}{says}", plain(&name));
                // The names of others end like this one, too: "Melkorin" and "N".
                let of_them = |text: &String| {
                    text.match_indices(&says)
                        .any(|(at, _)| !text[..at].ends_with(char::is_alphabetic))
                };
                if !texts.iter().any(of_them) {
                    continue;
                }
                let mut all = self.facts.left_alone.iter().flatten();
                assert!(
                    all.any(|one| *one == (name.clone(), taken_over)),
                    "{}\n\nothers read {says:?}, and Rust has {:?}",
                    self.story(),
                    self.facts.left_alone
                );
                self.facts.events.push(if taken_over {
                    "others read of a takeover"
                } else {
                    "others read of a lost link"
                });
            }
        }
        let now = std::mem::take(&mut self.facts.left_alone[0]);
        self.facts.left_alone[1] = now;
    }

    /// What has come up in the last pulse.
    pub fn events(&self) -> &[&'static str] {
        &self.facts.events
    }

    /// The saves have what they should, of all those that were ever made.
    ///
    /// # Panics
    ///
    /// If they do not.
    pub fn compare_saves(&mut self, names: &[&str]) {
        let story = self.story();
        for name in names {
            let theirs = self.game.saved(name);
            let path = self.game.world.save_path(&name.to_ascii_lowercase());
            let name = Name::saved(name.as_bytes().to_vec());
            let ours = self.facts.saves.get_mut(&name);
            let Some(ours) = ours.filter(|save| save.readable) else {
                assert!(
                    theirs.is_empty(),
                    "{story}\n\n{name:?} has a save in C++: {theirs:?}"
                );
                continue;
            };
            assert!(!theirs.is_empty(), "{story}\n\n{name:?} has no save in C++");
            let account = &mut ours.account;
            let theirs_name = Name::saved(theirs["name"].as_bytes().to_vec());
            assert_eq!(theirs_name, name, "{story}");
            if !ours.copied {
                assert_eq!(theirs_name.as_bytes(), account.name.as_bytes());
            }
            let password = Password::saved(theirs["hash"].as_bytes());
            assert_eq!(password, account.password, "{story}");
            let description = theirs.get("description").map(|text| unhex(text));
            assert_eq!(description, account.description, "{story}");
            let file = std::fs::read(path).unwrap();
            let file = save::read(&file).expect("the C++ server reads it, too");
            if let Some(first) = &ours.first {
                let mut first = first.save().clone();
                if ours.is_changed {
                    // The C++ server gives whoever has no rule for hit points one as it reads their
                    // save, and the Rust one as they come in.
                    first.character.hit_point_rule = 1;
                }
                assert_eq!(*file.save(), first, "{story}");
            }
            of_the_world(ours, &theirs);
            let read = player::account(file.save());
            let is_called = match ours.copied {
                true => ours.account.name.clone(),
                false => read.name.clone(),
            };
            let read = Account {
                name: is_called,
                ..read
            };
            assert_eq!(read, ours.account, "{story}");
        }
    }
}

/// What the world and the saves make of a character, and not the login, is as the C++ server has
/// saved it.
fn of_the_world(save: &mut Save, theirs: &BTreeMap<String, String>) {
    let account = &mut save.account;
    let numbers = |what: &str| -> Vec<i64> {
        let words = theirs[what].split(' ');
        words.map(|word| word.parse().unwrap()).collect()
    };
    account.room = Room(numbers("where")[0]);
    account.home = Room(numbers("where")[1]);
    account.level = numbers("level")[0].try_into().unwrap();
    account.trust = numbers("may")[0].try_into().unwrap();
    let flags = numbers("may")[1].try_into().unwrap();
    account.denied = flags & DENIED != 0;
    account.reader = reader(flags);
    account.unseen_below = numbers("may")[2].try_into().unwrap();
    account.host = Some(unhex(&theirs["host"])).filter(|host| !host.is_empty());
    account.protected = theirs["protected"] == "1";
    save.rests = Some((numbers("rests")[0], numbers("rests")[1] == 1));
}
