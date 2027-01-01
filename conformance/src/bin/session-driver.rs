//! Lets `spock test` drive connections and characters: the driver for the tests in
//! spec/session.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `SESSION` names
//! (`drive/session.c`), and with `--rust` `game::session`. With `--unreadable` the first body cannot
//! be read after login. Three more are the Rust one with a mistake
//! that spock must notice: with `--end-by-name` the end of a connection, and with `--line-by-name` a
//! line, counts for whoever controls the character that the connection once had, and with
//! `--writes-over` a new name can be that of somebody who has a save.
//!
//! After each step the Rust driver reads the bodies from the live world and matches each to a seat
//! in the sessions. It models saves and the callbacks that supply a body, a title and a password.
//! Both drivers remember the names typed and the order in which the connections came.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use conformance::effects::rust::{somebody, world};
use conformance::session::{Game, PASSWORD, state, unhex};
use game::boards::Ended;
use game::calendar::UnixTime;
use game::channels::log;
use game::random::{Chances, Random};
use game::save::InFile;
use game::session::{
    Account, Addresses, Arrival, At, Back, Change, Door, Entry, Hash, Heard, Help, Id, Load, Name,
    Newcomer, Newcomers, NotRenamed, Outside, Password, Reader, Returning, Room, Salt, Seat,
    Sessions, Site, Standing, Unreadable,
};
use game::world::live::{Login, Player, Things, World};
use game::world::template::Notice;
use serde_json::{Value, json};

/// Those of the model `control`.
const CONNS: [&str; 3] = ["c1", "c2", "c3"];
/// Those that a model can have.
const NAMES: [&str; 2] = ["zorbane", "melkorin"];
/// Loads the others, in the C++ server.
const GOD: &str = "korbath";

/// A connection, by the order in which they come, from 0 on.
type Number = usize;

/// The server, or `game::session` with as little around it as it needs.
trait Server {
    /// Nobody is connected, and each of these has a save and no title.
    fn start_again(&mut self, names: &[&str]);
    fn connect(&mut self);
    /// These lines are there when the server looks for lines the next time, each from another
    /// connection. One that is gone sends its line all the same.
    fn send(&mut self, lines: &[(Number, &str)]);
    /// The client closes its end, also if the server has closed the connection long ago.
    fn hang_up(&mut self, conn: Number);
    fn leave(&mut self, name: &str);
    /// `load player`.
    fn load(&mut self, name: &str);
    /// A god gives a player another name. Whether they have it now.
    fn rename(&mut self, name: &str, new: &str) -> bool;
    /// As the model has it, or `None` if the server has something else.
    fn stage(&mut self, conn: Number) -> Option<&'static str>;
    fn bodies(&mut self) -> Vec<(String, Option<Number>)>;
    /// What the save has, or `None` if there is no save.
    fn title(&mut self, name: &str) -> Option<String>;
    fn end(self: Box<Self>);
}

// ---- The C++ server ----

struct Cpp {
    game: Game,
    /// How many clients there were before the first of the model.
    before: u32,
}

impl Cpp {
    fn client(&self, conn: Number) -> u32 {
        self.before + 1 + u32::try_from(conn).unwrap()
    }
}

impl Server for Cpp {
    fn start_again(&mut self, names: &[&str]) {
        self.game.start_again(1);
        for name in names {
            let client = self.game.make(name);
            // Whoever has never played is of level 0, and cannot use `title`.
            assert_eq!(self.game.types(client, "1").state, Some(state::PLAYING));
            assert_eq!(self.game.types(client, "quit").state, Some(state::MENU));
            assert_eq!(self.game.types(client, "0").state, None);
        }
        let god = self.game.make(GOD);
        assert_eq!(self.game.types(god, "1").state, Some(state::PLAYING));
        self.game.see(&format!("set {GOD} trust 9"));
        self.game.see(&format!("set {GOD} level 60"));
        self.before = god;
    }

    fn connect(&mut self) {
        self.game.connect("10.0.0.2");
        self.game.see("pulse");
    }

    fn send(&mut self, lines: &[(Number, &str)]) {
        for (conn, line) in lines {
            self.game.send(self.client(*conn), line);
        }
        self.game.see("pulse");
    }

    fn hang_up(&mut self, conn: Number) {
        self.game.see(&format!("hangup {}", self.client(conn)));
        self.game.see("pulse");
    }

    fn leave(&mut self, name: &str) {
        self.game.see(&format!("gone {name}"));
        self.game.see("pulse");
    }

    fn load(&mut self, name: &str) {
        self.game.types(self.before, &format!("load player {name}"));
    }

    fn rename(&mut self, name: &str, new: &str) -> bool {
        let done = self.game.ask(&format!("rename {name} {new}")) == ["1"];
        self.game.see("pulse");
        done
    }

    fn stage(&mut self, conn: Number) -> Option<&'static str> {
        let client = self.client(conn);
        // One that was closed before is not in the answer any more.
        let clients = self.game.see("see").clients;
        match clients.get(&client).and_then(|client| client.state) {
            None => Some("Gone"),
            Some(1) => Some("AtName"),
            Some(3) => Some("AtPassword"),
            Some(32) => Some("TakingOver"),
            Some(state::NEWS | state::MENU) => Some("AtMenu"),
            Some(state::PLAYING) => Some("Playing"),
            Some(_) => None,
        }
    }

    fn bodies(&mut self) -> Vec<(String, Option<Number>)> {
        let bodies = self.game.see("see").bodies.into_iter();
        let bodies = bodies.map(|body| (body.name.to_lowercase(), body.by));
        bodies
            .filter(|(name, _)| name != GOD)
            .map(|(name, by)| (name, by.map(|by| (by - self.before - 1) as Number)))
            .collect()
    }

    fn title(&mut self, name: &str) -> Option<String> {
        let save = self.game.saved(name);
        Some(String::from_utf8(unhex(save.get("title")?)).unwrap())
    }

    fn end(self: Box<Self>) {
        self.game.end();
    }
}

// ---- The Rust one ----

struct Saves {
    /// A title for each character, in the world or not.
    titles: BTreeMap<String, String>,
    world: World,
    unreadable: bool,
}

impl Saves {
    /// Only a handoff from entering or `load player` can put a player in this world.
    fn admit(&mut self, arrival: Arrival) {
        let login = Login::new(arrival, password());
        let body = somebody(&mut self.world);
        self.world.enter_player(login, body, Player::default());
    }
}

fn key(name: &Name) -> String {
    String::from_utf8(name.as_bytes().to_ascii_lowercase()).unwrap()
}

fn password() -> Password {
    Password::Hash(hash_of(PASSWORD.as_bytes()))
}

fn account(name: &Name, room: Room) -> Account {
    Account {
        name: name.clone(),
        password: password(),
        trust: 0,
        unseen_below: 0,
        level: 1,
        denied: false,
        protected: false,
        reader: Reader {
            colors: false,
            pages: true,
            compact: false,
        },
        room,
        home: Room(0),
        host: None,
        description: None,
        menu: Default::default(),
    }
}

/// Not the real one, but as good for one password.
fn hash_of(typed: &[u8]) -> Hash {
    let mut letters = [b'.'; 13];
    letters[2..2 + typed.len()].copy_from_slice(typed);
    Hash::of(&letters).unwrap()
}

impl Chances for Saves {
    fn random(&mut self) -> &mut impl Random {
        self
    }
}

impl Outside for Saves {
    fn current_text(&self, _: &game::session::Surface) -> Option<&[u8]> {
        unreachable!("no paper here")
    }

    fn keeps_text(&mut self, _: &Name, _: &game::session::Surface, _: Vec<u8>) -> bool {
        unreachable!("no paper here")
    }

    fn load(&mut self, _: &mut Sessions, name: &Name) -> Load {
        if self.titles.contains_key(&key(name)) {
            Load::Found(account(name, Room::AUTO_SAVED))
        } else {
            Load::Nobody
        }
    }

    fn create(&mut self, _: &mut Sessions, newcomer: &Newcomer, _: &[u8]) {
        panic!("nobody makes {:?}", newcomer.name);
    }

    fn change(&mut self, _: &mut Sessions, name: &Name, _: Change<'_>) -> Result<(), InFile> {
        panic!("nobody changes {name:?}");
    }

    fn delete(&mut self, _: &mut Sessions, account: &Account) {
        self.titles.remove(&key(&account.name));
    }

    fn crypt(&mut self, typed: &[u8], _: Salt) -> Option<Hash> {
        Some(hash_of(typed))
    }

    fn now(&mut self) -> UnixTime {
        UnixTime(1_000_000_000)
    }

    fn is_monster(&mut self, _: &Name) -> bool {
        false
    }

    fn is_room(&mut self, _: Room) -> bool {
        true
    }

    fn help(&mut self, _: &mut Sessions, _: &[u8]) -> Help {
        Help::Short(Vec::new())
    }

    fn reader(&mut self, body: &Name) -> Reader {
        account(body, Room::NOWHERE).reader
    }

    fn enter(&mut self, _: &mut Sessions, entry: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        if std::mem::take(&mut self.unreadable) {
            return Err(Unreadable);
        }
        self.admit(entry.arrival);
        Ok(Vec::new())
    }

    fn is_denied(&mut self, _: &Name) -> bool {
        false
    }

    fn lost_link(&mut self, _: &mut Sessions, seat: &Seat, _: bool) {
        assert!(self.world.find_player(seat.body()).is_some());
    }

    fn left_the_menu(&mut self, _: &mut Sessions, _: &Name) {}

    fn written(&mut self, _: Notice, _: Vec<u8>) {
        panic!("no god writes for everybody here");
    }

    fn today(&mut self, _: bool) -> Vec<u8> {
        Vec::new()
    }

    fn posted(&mut self, _: &mut Sessions, _: Ended) -> Option<Vec<u8>> {
        panic!("nobody writes on a board here")
    }

    fn logs(&mut self, _: &mut Sessions, _: log::Entry<'_>) {}

    fn back(&mut self, _: &mut Sessions, seat: &Seat, _: Returning<'_>) -> Back {
        assert!(self.world.find_player(seat.body()).is_some());
        Back::default()
    }

    fn saved_standing(&mut self, _: &mut Sessions, _: &Name) -> Option<Standing> {
        None
    }

    fn weekday_hour(&mut self, _: UnixTime) -> Option<(u8, u8)> {
        None
    }

    fn ctime(&mut self, _: UnixTime) -> Vec<u8> {
        Vec::new()
    }

    fn standing(&mut self, _: &Name) -> Standing {
        Standing::default()
    }

    fn newest_first(&mut self, _: &mut Vec<Name>) {}
}

/// Nobody here makes a character.
impl Random for Saves {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        panic!("a random number from {from} to {to}")
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        self.number(from, to)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Usual,
    Unreadable,
    EndByName,
    LineByName,
    WritesOver,
}

struct Rust {
    sessions: Sessions,
    saves: Saves,
    ids: Vec<Id>,
    /// The character that each connection once controlled, for the mistakes with names.
    had: BTreeMap<Number, Name>,
    case: Case,
}

impl Rust {
    fn new(case: Case) -> Rust {
        let door = Door {
            locked: false,
            lawful: false,
            newcomers: Newcomers::Welcome,
            nobody_yet: false,
            passwords: true,
        };
        Rust {
            sessions: Sessions::new(door, Vec::new(), Addresses::default()),
            saves: Saves {
                titles: BTreeMap::new(),
                world: world(),
                unreadable: case == Case::Unreadable,
            },
            ids: Vec::new(),
            had: BTreeMap::new(),
            case,
        }
    }

    /// Whose end or line it is: that of the connection, but for the mistakes.
    fn meant(&self, conn: Number, case: Case) -> Id {
        let now = self
            .had
            .get(&conn)
            .and_then(|had| self.sessions.controller(had));
        let by_name = now.filter(|_| self.case == case);
        by_name.unwrap_or(self.ids[conn])
    }

    fn note(&mut self) {
        for (name, by) in self.sessions.bodies() {
            let conn = self.ids.iter().position(|id| Some(*id) == by);
            if let Some(conn) = conn {
                self.had.insert(conn, name.clone());
            }
        }
    }
}

impl Server for Rust {
    fn start_again(&mut self, names: &[&str]) {
        *self = Rust::new(self.case);
        let saves = names.iter().map(|name| ((*name).to_owned(), String::new()));
        self.saves.titles = saves.collect();
    }

    fn connect(&mut self) {
        let sent = self.sessions.connect(b"10.0.0.2".to_vec(), b"");
        self.ids.push(sent.to);
    }

    fn send(&mut self, lines: &[(Number, &str)]) {
        let mut lines = lines.to_vec();
        // The newest connection first.
        lines.sort_by_key(|(conn, _)| std::cmp::Reverse(*conn));
        for (conn, line) in lines {
            let id = self.meant(conn, Case::LineByName);
            let heard = self
                .sessions
                .line(id, line.as_bytes(), Site::Open, &mut self.saves);
            if let Heard::Command(name, line) = heard {
                let line = std::str::from_utf8(line).unwrap();
                if let Some(title) = line.strip_prefix("title ") {
                    self.saves.titles.insert(key(&name), title.to_owned());
                }
            }
            self.note();
        }
    }

    fn hang_up(&mut self, conn: Number) {
        let id = self.meant(conn, Case::EndByName);
        self.sessions.lost(id, &mut self.saves);
    }

    fn leave(&mut self, name: &str) {
        let name = Name::saved(name.as_bytes().to_vec());
        let world = &mut self.saves.world;
        let who = world.find_player(&name).expect("a player who can leave");
        // The title stays in the modeled save. There is no equipment or file to write.
        let (body, _) = world.extract_unsaved(who, Things::Go).expect("alive");
        let account = account(body.login().unwrap().name(), Room::NOWHERE);
        // The spec knows who is at the menu again, and not what they read there.
        let _ = self.sessions.left_the_world(account, &mut self.saves);
    }

    fn load(&mut self, name: &str) {
        // The retry must follow a failed handoff, even if an earlier error also closed the link.
        assert!(
            !self.saves.unreadable,
            "the failed entry did not reach the world"
        );
        // A refusal shows: the body is not there.
        if self.saves.titles.contains_key(name)
            && let Ok(arrival) = self.sessions.load(Name::saved(name.as_bytes().to_vec()))
        {
            self.saves.admit(arrival);
        }
    }

    fn rename(&mut self, name: &str, new: &str) -> bool {
        let old = Name::saved(name.as_bytes().to_vec());
        let Saves { titles, world, .. } = &mut self.saves;
        let Some(who) = world.find_player(&old) else {
            return false;
        };
        world
            .rename_player(who, new.as_bytes(), &mut self.sessions, |old, new| {
                if titles.contains_key(new.as_str()) && self.case != Case::WritesOver {
                    return Err(NotRenamed::Taken);
                }
                let save = titles.remove(old.as_str()).ok_or(NotRenamed::Files(()))?;
                titles.insert(new.as_str().to_owned(), save);
                Ok(())
            })
            .is_ok()
    }

    fn stage(&mut self, conn: Number) -> Option<&'static str> {
        match self.sessions.at(self.ids[conn]) {
            None => Some("Gone"),
            Some(At::Name) => Some("AtName"),
            Some(At::Password) => Some("AtPassword"),
            Some(At::TakeOver) => Some("TakingOver"),
            Some(At::News | At::Menu) => Some("AtMenu"),
            Some(At::Playing) => Some("Playing"),
            Some(_) => None,
        }
    }

    fn bodies(&mut self) -> Vec<(String, Option<Number>)> {
        let number = |by: Id| self.ids.iter().position(|id| *id == by).unwrap();
        let mut seats = self.sessions.bodies();
        let mut bodies = Vec::new();
        // Match one for one, including bodies without a controller. Looking up the
        // controller alone would hide a missing seat on a player who is adrift.
        for (_, character) in self.saves.world.characters() {
            let name = character.login().expect("only players").name();
            let at = seats.iter().position(|(body, _)| *body == name);
            let (_, by) = seats.swap_remove(at.expect("body without a seat"));
            assert_eq!(by, self.sessions.controller(name));
            if let Some(id) = by {
                assert_eq!(self.sessions.body_of(id), Some(name));
            }
            bodies.push((key(name), by.map(number)));
        }
        assert!(seats.is_empty(), "seats without bodies: {seats:?}");
        bodies
    }

    fn title(&mut self, name: &str) -> Option<String> {
        self.saves.titles.get(name).cloned()
    }

    fn end(self: Box<Self>) {}
}

// ---- What spock asks ----

struct Driver {
    server: Box<dyn Server>,
    /// The characters that the model has.
    names: Vec<&'static str>,
    /// Those that have come, in their order, each with the name that it has typed.
    conns: Vec<(&'static str, Option<&'static str>)>,
}

fn known(all: &[&'static str], value: &Value) -> &'static str {
    let found = all.iter().copied().find(|one| Some(*one) == value.as_str());
    found.unwrap_or_else(|| panic!("who is {value}?"))
}

impl Driver {
    fn number(&self, conn: &str) -> Option<Number> {
        self.conns.iter().position(|(name, _)| *name == conn)
    }

    fn stage(&mut self, conn: &str) -> &'static str {
        match self.number(conn) {
            None => "Unused",
            Some(number) => self.server.stage(number).expect("a stage of the model"),
        }
    }

    fn is_there(&mut self, name: &str) -> bool {
        self.server.bodies().iter().any(|(body, _)| body == name)
    }

    /// Somebody has a save with this name, or is at the login with it.
    fn is_of_somebody(&mut self, name: &'static str) -> bool {
        let conns = self.conns.clone();
        let mut named = conns.iter().filter(|(_, named)| *named == Some(name));
        let uses = named.any(|(conn, _)| !matches!(self.stage(conn), "AtName" | "Gone"));
        uses || self.server.title(name).is_some()
    }

    fn controller(&mut self, name: &str) -> Option<Number> {
        let bodies = self.server.bodies();
        let body = bodies.into_iter().find(|(body, _)| body == name)?;
        body.1
    }

    /// Does this if the connection is in the middle of that, and has this name.
    fn types(&mut self, conn: &str, at: &str, name: &str, lines: &[&str]) -> bool {
        if self.stage(conn) != at {
            return false;
        }
        let number = self.number(conn).unwrap();
        if self.conns[number].1 != Some(name) {
            return false;
        }
        for line in lines {
            self.server.send(&[(number, line)]);
        }
        true
    }

    fn step(&mut self, action: &str, args: &Value) -> bool {
        let conn = |n: usize| known(&CONNS, &args[n]);
        let names = self.names.clone();
        let name = |n: usize| known(&names, &args[n]);
        match action {
            "connect" => {
                if self.number(conn(0)).is_some() {
                    return false;
                }
                self.server.connect();
                self.conns.push((conn(0), None));
                true
            }
            "give_name" => {
                // Whoever types a name that nobody has begins to make a character.
                if self.stage(conn(0)) != "AtName" || self.server.title(name(1)).is_none() {
                    return false;
                }
                let number = self.number(conn(0)).unwrap();
                self.server.send(&[(number, name(1))]);
                self.conns[number].1 = Some(name(1));
                true
            }
            "right_password" => self.types(conn(0), "AtPassword", name(1), &[PASSWORD]),
            "take_the_name" => {
                self.controller(name(1)).is_none()
                    && self.types(conn(0), "TakingOver", name(1), &[PASSWORD])
            }
            "take_the_body" => {
                let (Some(new), Some(old)) = (self.number(conn(0)), self.number(conn(2))) else {
                    return false;
                };
                if self.stage(conn(0)) != "TakingOver"
                    || self.conns[new].1 != Some(name(1))
                    || self.controller(name(1)) != Some(old)
                {
                    return false;
                }
                let mut lines = vec![(new, PASSWORD)];
                // The lines of the newest connection are done first. So one that the old one has
                // sent by then is too late, and must go nowhere.
                if new > old {
                    lines.push((old, "title too late"));
                }
                self.server.send(&lines);
                true
            }
            "enter" | "failed_entry" => self.types(conn(0), "AtMenu", name(1), &["", "1"]),
            "end" => {
                if matches!(self.stage(conn(0)), "Unused" | "Gone") {
                    return false;
                }
                let number = self.number(conn(0)).unwrap();
                self.server.hang_up(number);
                true
            }
            "leave" => {
                let there = self.is_there(name(0));
                if there {
                    self.server.leave(name(0));
                }
                there
            }
            "delete" => self.types(conn(0), "AtMenu", name(1), &["", "5", "y"]),
            // The server refuses this itself, and `load` too.
            "rename" => {
                let by = self.controller(name(0));
                let done = self.server.rename(name(0), name(1));
                if let Some(by) = by.filter(|_| done) {
                    self.conns[by].1 = Some(name(1));
                }
                done
            }
            "ask_for_a_name_of_somebody" => {
                let asks =
                    self.is_there(name(0)) && name(0) != name(1) && self.is_of_somebody(name(1));
                if asks {
                    // That it is refused is seen in the state.
                    self.server.rename(name(0), name(1));
                }
                asks
            }
            "load" => {
                let before = self.server.bodies().len();
                self.server.load(name(0));
                self.server.bodies().len() > before
            }
            "command" => {
                let title = format!("title of {}", conn(0));
                self.types(conn(0), "Playing", name(1), &[&title, "save"])
            }
            "late_end" | "late_line" => {
                let gone = self.stage(conn(0)) == "Gone";
                let Some(number) = self.number(conn(0)).filter(|_| gone) else {
                    return false;
                };
                if self.conns[number].1 != Some(name(1)) {
                    return false;
                }
                if action == "late_end" {
                    self.server.hang_up(number);
                } else {
                    let title = format!("title of {}", conn(0));
                    self.server.send(&[(number, &title)]);
                }
                true
            }
            _ => panic!("no such step: {action}"),
        }
    }

    fn state(&mut self) -> Value {
        let stages = CONNS.map(|conn| (conn, self.stage(conn)));
        let arrived = CONNS.map(|conn| (conn, self.number(conn).unwrap_or(0)));
        let named = self.conns.iter();
        let named: Vec<_> = named.filter_map(|(c, n)| Some((c, (*n)?))).collect();
        let bodies = self.server.bodies();
        let world: BTreeSet<&String> = bodies.iter().map(|(name, _)| name).collect();
        assert_eq!(world.len(), bodies.len(), "twice in the world: {bodies:?}");
        let link = bodies.iter();
        let link: Vec<_> = link
            .filter_map(|(name, by)| Some((name, self.conns[(*by)?].0)))
            .collect();
        let names = self.names.iter();
        let titles: Vec<_> = names.map(|name| (*name, self.server.title(name))).collect();
        let free = titles.iter().filter(|(_, title)| title.is_none());
        let free: Vec<_> = free.map(|(name, _)| name).collect();
        let title: Vec<_> = titles
            .iter()
            .filter_map(|(name, title)| Some((name, title.as_ref()?.strip_prefix("of ")?)))
            .collect();
        json!({
            "stage": stages,
            "named": named,
            "free": free,
            "arrived": arrived,
            "count": self.conns.len(),
            "world": world,
            "link": link,
            "title": title,
        })
    }
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let server: Box<dyn Server> = match words.first().copied() {
        Some("--cpp") => {
            let program = std::env::var_os("SESSION").expect("SESSION is not set");
            Box::new(Cpp {
                game: Game::of(program.into()),
                before: 0,
            })
        }
        Some("--rust") => Box::new(Rust::new(Case::Usual)),
        Some("--unreadable") => Box::new(Rust::new(Case::Unreadable)),
        Some("--end-by-name") => Box::new(Rust::new(Case::EndByName)),
        Some("--line-by-name") => Box::new(Rust::new(Case::LineByName)),
        Some("--writes-over") => Box::new(Rust::new(Case::WritesOver)),
        _ => panic!(
            "--cpp, --rust, --unreadable, --end-by-name, --line-by-name or --writes-over, and the characters"
        ),
    };
    let mut driver = Driver {
        server,
        names: NAMES
            .into_iter()
            .filter(|name| words.contains(name))
            .collect(),
        conns: Vec::new(),
    };
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => {
                driver.server.start_again(&driver.names);
                driver.conns.clear();
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.strip_prefix("Game::").unwrap();
                if !driver.step(action, &request["args"]) {
                    outcome = "refused";
                }
            }
            Some("quit") => break,
            _ => panic!("what is {request}?"),
        }
        let state = driver.state();
        println!("{}", json!({"outcome": outcome, "state": state}));
        std::io::stdout().flush().unwrap();
    }
    driver.server.end();
}
