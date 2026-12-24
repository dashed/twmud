//! Lets `spock test` drive connections and characters: the driver for the tests in
//! spec/session.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `SESSION` names
//! (`drive/session.c`), and with `--rust` `game::session`. Two more are the Rust one with a mistake
//! that spock must notice: with `--end-by-name` the end of a connection, and with `--line-by-name` a
//! line, counts for whoever controls the character that the connection once had.
//!
//! What each connection is in the middle of, whose bodies are in the world and who controls them is
//! asked of the server after each step, and who has last done something with a character is read
//! from its save. This program knows itself only what it has typed: the names, and who came first.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use conformance::session::{Game, PASSWORD, state, unhex};
use game::calendar::UnixTime;
use game::random::Random;
use game::session::{
    Account, At, Back, Change, Door, Entry, Hash, Heard, Help, Id, Load, Name, Newcomer, Newcomers,
    News, Outside, Password, Reader, Room, Salt, Seat, Sessions, Site, Unreadable,
};
use serde_json::{Value, json};

/// Those of the model `control`.
const CONNS: [&str; 3] = ["c1", "c2", "c3"];
const NAMES: [&str; 2] = ["zorbane", "melkorin"];
/// Loads the others, in the C++ server.
const GOD: &str = "korbath";

/// A connection, by the order in which they come, from 0 on.
type Number = usize;

/// The server, or `game::session` with as little around it as it needs.
trait Server {
    /// Nobody is connected, and each of [`NAMES`] has a save and no title.
    fn start_again(&mut self);
    fn connect(&mut self);
    /// These lines are there when the server looks for lines the next time, each from another
    /// connection. One that is gone sends its line all the same.
    fn send(&mut self, lines: &[(Number, &str)]);
    /// The client closes its end, also if the server has closed the connection long ago.
    fn hang_up(&mut self, conn: Number);
    fn leave(&mut self, name: &str);
    /// `load player`.
    fn load(&mut self, name: &str);
    /// As the model has it, or `None` if the server has something else.
    fn stage(&mut self, conn: Number) -> Option<&'static str>;
    fn bodies(&mut self) -> Vec<(String, Option<Number>)>;
    /// What the save has.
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
    fn start_again(&mut self) {
        self.game.start_again(1);
        for name in NAMES {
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
        let title = unhex(&self.game.saved(name)["title"]);
        Some(String::from_utf8(title).unwrap())
    }

    fn end(self: Box<Self>) {
        self.game.end();
    }
}

// ---- The Rust one ----

/// A title for each character, in the world or not.
#[derive(Default)]
struct Saves(BTreeMap<String, Option<String>>);

fn key(name: &Name) -> String {
    String::from_utf8(name.as_bytes().to_ascii_lowercase()).unwrap()
}

fn account(name: &Name, room: Room) -> Account {
    Account {
        name: name.clone(),
        password: Password::Hash(hash_of(PASSWORD.as_bytes())),
        trust: 0,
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
    }
}

/// Not the real one, but as good for one password.
fn hash_of(typed: &[u8]) -> Hash {
    let mut letters = [b'.'; 13];
    letters[2..2 + typed.len()].copy_from_slice(typed);
    Hash::of(&letters).unwrap()
}

impl Outside for Saves {
    fn load(&mut self, name: &Name) -> Load {
        if self.0.contains_key(&key(name)) {
            Load::Found(account(name, Room::AUTO_SAVED))
        } else {
            Load::Nobody
        }
    }

    fn create(&mut self, newcomer: &Newcomer, _: &[u8]) {
        panic!("nobody makes {:?}", newcomer.name);
    }

    fn change(&mut self, name: &Name, _: Change<'_>) -> bool {
        panic!("nobody changes {name:?}");
    }

    fn delete(&mut self, account: &Account) {
        panic!("nobody deletes {:?}", account.name);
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

    fn help(&mut self, _: &[u8]) -> Help {
        Help::Short(Vec::new())
    }

    fn reader(&mut self, body: &Name) -> Reader {
        account(body, Room::NOWHERE).reader
    }

    fn enter(&mut self, _: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        Ok(Vec::new())
    }

    fn is_denied(&mut self, _: &Name) -> bool {
        false
    }

    fn lost_link(&mut self, _: &Seat, _: bool) {}

    fn back(&mut self, _: &Seat, _: &[u8]) -> Back {
        Back::default()
    }
}

/// Nobody here makes a character.
struct NoRandom;

impl Random for NoRandom {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        panic!("a random number from {from} to {to}")
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        self.number(from, to)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mistake {
    None,
    EndByName,
    LineByName,
}

struct Rust {
    sessions: Sessions,
    saves: Saves,
    ids: Vec<Id>,
    /// The character that each connection once controlled, for the two mistakes.
    had: BTreeMap<Number, Name>,
    mistake: Mistake,
}

impl Rust {
    fn new(mistake: Mistake) -> Rust {
        let door = Door {
            locked: false,
            newcomers: Newcomers::Welcome,
            nobody_yet: false,
            passwords: true,
        };
        let news = News {
            today: Vec::new(),
            for_gods: Vec::new(),
            story: Vec::new(),
        };
        Rust {
            sessions: Sessions::new(door, news),
            saves: Saves::default(),
            ids: Vec::new(),
            had: BTreeMap::new(),
            mistake,
        }
    }

    /// Whose end or line it is: that of the connection, but for the mistakes.
    fn meant(&self, conn: Number, mistake: Mistake) -> Id {
        let now = self
            .had
            .get(&conn)
            .and_then(|had| self.sessions.controller(had));
        let by_name = now.filter(|_| self.mistake == mistake);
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
    fn start_again(&mut self) {
        *self = Rust::new(self.mistake);
        self.saves.0 = NAMES.map(|name| (name.to_owned(), None)).into();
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
            let id = self.meant(conn, Mistake::LineByName);
            let heard = self.sessions.line(
                id,
                line.as_bytes(),
                Site::Open,
                &mut self.saves,
                &mut NoRandom,
            );
            if let Heard::Command(name, line) = heard {
                let line = std::str::from_utf8(line).unwrap();
                if let Some(title) = line.strip_prefix("title ") {
                    self.saves.0.insert(key(&name), Some(title.to_owned()));
                }
            }
            self.note();
        }
    }

    fn hang_up(&mut self, conn: Number) {
        let id = self.meant(conn, Mistake::EndByName);
        self.sessions.lost(id, &mut self.saves);
    }

    fn leave(&mut self, name: &str) {
        let name = Name::saved(name.as_bytes().to_vec());
        self.sessions.left_the_world(account(&name, Room::NOWHERE));
    }

    fn load(&mut self, name: &str) {
        // A refusal shows: the body is not there.
        let _ = self.sessions.load(Name::saved(name.as_bytes().to_vec()));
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
        let bodies = self.sessions.bodies().into_iter();
        bodies
            .map(|(name, by)| (key(name), by.map(number)))
            .collect()
    }

    fn title(&mut self, name: &str) -> Option<String> {
        self.saves.0[name].clone()
    }

    fn end(self: Box<Self>) {}
}

// ---- What spock asks ----

struct Driver {
    server: Box<dyn Server>,
    /// Those that have come, in their order, each with the name that it has typed.
    conns: Vec<(&'static str, Option<&'static str>)>,
}

fn known<const N: usize>(all: [&'static str; N], value: &Value) -> &'static str {
    let found = all.into_iter().find(|one| Some(*one) == value.as_str());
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
        let conn = |n: usize| known(CONNS, &args[n]);
        let name = |n: usize| known(NAMES, &args[n]);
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
                if self.stage(conn(0)) != "AtName" {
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
            "enter" => self.types(conn(0), "AtMenu", name(1), &["", "1"]),
            "end" => {
                if matches!(self.stage(conn(0)), "Unused" | "Gone") {
                    return false;
                }
                let number = self.number(conn(0)).unwrap();
                self.server.hang_up(number);
                true
            }
            "leave" => {
                let there = self.server.bodies().iter().any(|body| body.0 == name(0));
                if there {
                    self.server.leave(name(0));
                }
                there
            }
            // The server refuses this itself.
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
        let titles = NAMES.map(|name| (name, self.server.title(name)));
        let title: Vec<_> = titles
            .iter()
            .filter_map(|(name, title)| Some((name, title.as_ref()?.strip_prefix("of ")?)))
            .collect();
        json!({
            "stage": stages,
            "named": named,
            "arrived": arrived,
            "count": self.conns.len(),
            "world": world,
            "link": link,
            "title": title,
        })
    }
}

fn main() {
    let mode = std::env::args().nth(1);
    let server: Box<dyn Server> = match mode.as_deref() {
        Some("--cpp") => {
            let program = std::env::var_os("SESSION").expect("SESSION is not set");
            Box::new(Cpp {
                game: Game::of(program.into()),
                before: 0,
            })
        }
        Some("--rust") => Box::new(Rust::new(Mistake::None)),
        Some("--end-by-name") => Box::new(Rust::new(Mistake::EndByName)),
        Some("--line-by-name") => Box::new(Rust::new(Mistake::LineByName)),
        _ => panic!("--cpp, --rust, --end-by-name or --line-by-name"),
    };
    let mut driver = Driver {
        server,
        conns: Vec::new(),
    };
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => {
                driver.server.start_again();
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
