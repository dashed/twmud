//! The C++ server: a whole game with a god, who has put the board on the floor.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use conformance::session::{Game, hex, state, unhex};

use super::field::{BOTH, Description, LOST, Seen, Told, Workshop};
use super::{ELSEWHERE, FILE, GOD, OTHER_FILE, ROOM, Server, Way};

/// A shape in which somebody can write.
const WOLF: u32 = 60;
/// They have done nothing for so many hours when they are pulled into the void.
const IDLE: usize = 12;
const NOT_MADE: &str = "Can't create 3096.messages.tmp";

pub struct Cpp {
    game: Game,
    /// The name and the client of each who is in the game.
    people: BTreeMap<String, (String, u32)>,
}

impl Cpp {
    pub fn new(program: PathBuf) -> Cpp {
        Cpp {
            game: Game::of(program),
            people: BTreeMap::new(),
        }
    }

    fn file_name(&self) -> PathBuf {
        self.game.lib().join(FILE)
    }

    /// While this is a folder, no new file can be there.
    fn new_file(&self) -> PathBuf {
        self.game.lib().join(format!("{FILE}.tmp"))
    }

    fn plays(&mut self, person: &str) -> (String, u32) {
        self.people[person].clone()
    }

    /// How often the log says that a board was not saved.
    fn failed(&self) -> usize {
        self.game.log().matches(NOT_MADE).count()
    }
}

impl Server for Cpp {
    fn starts(&mut self) {
        self.game.crash();
        let _ = fs::remove_file(self.game.lib().join(OTHER_FILE));
        self.game.start_again(1);
        self.people.clear();
        self.comes(GOD, "zorbane");
        self.game.see("set zorbane trust 9");
        for (board, room) in [(3092, ELSEWHERE), (3096, ROOM)] {
            self.game.see(&format!("place zorbane {room}"));
            self.game.see(&format!("give zorbane {board}"));
            self.game.see(&format!("do zorbane {}", hex(b"drop board")));
        }
        // They read a long list at once.
        self.says(GOD, "more");
    }

    fn set_disk(&mut self, can_save: bool) {
        let new = self.new_file();
        match (can_save, new.is_dir()) {
            (true, true) => fs::remove_dir(new).unwrap(),
            (false, false) => fs::create_dir(new).unwrap(),
            _ => {}
        }
    }

    fn file(&self) -> Option<Vec<u8>> {
        fs::read(self.file_name()).ok()
    }

    fn remove_file(&mut self) {
        let _ = fs::remove_file(self.file_name());
    }

    fn comes(&mut self, person: &str, name: &str) {
        let client = self.game.make(name);
        self.game.types(client, "1");
        self.game.see(&format!("place {name} {ROOM}"));
        self.game.see(&format!("set {name} trust 1"));
        self.people
            .insert(person.to_owned(), (name.to_owned(), client));
    }

    fn plays_now(&mut self, person: &str) -> bool {
        let Some((_, client)) = self.people.get(person).cloned() else {
            return false;
        };
        let clients = self.game.see("see").clients;
        let client = clients.get(&client);
        client.is_some_and(|client| client.state == Some(state::PLAYING))
    }

    fn is_shaped(&mut self, person: &str) -> bool {
        let (name, client) = self.plays(person);
        let bodies = self.game.ask("bodies");
        let mut own = bodies
            .iter()
            .map(|line| line.split(' ').collect::<Vec<_>>());
        // is NAME PLAYER SHAPE CLIENT OWN INTO THINGS
        let own = own.find(|line| line[1].eq_ignore_ascii_case(&name));
        own.is_some_and(|line| line[4] != client.to_string())
    }

    fn takes_shape(&mut self, person: &str) {
        let (name, _) = self.plays(person);
        self.game.see(&format!("shape {name} {WOLF}"));
    }

    fn is_back(&mut self, person: &str) {
        let (name, _) = self.plays(person);
        self.game.see(&format!("do {name} {}", hex(b"return")));
        // Their own body is where they were pulled into the void.
        self.game.see(&format!("place {name} {ROOM}"));
    }

    /// What they read, also if they had to wait before the server took the line.
    fn says(&mut self, person: &str, line: &str) -> String {
        let (_, client) = self.plays(person);
        // What they have still to read of what others did.
        self.game.see("pulse");
        self.game.send(client, line);
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&client).expect("connected").text();
            if !text.trim().is_empty() {
                // Behind it is the prompt, of a god as well.
                let is_prompt = |last: &str| last.ends_with("> ") || last.ends_with("] ");
                return match text.rsplit_once("\n\r") {
                    Some((text, last)) if is_prompt(last) => text.to_owned() + "\n\r",
                    _ => text,
                };
            }
        }
        panic!("no answer to {line}\n{}", self.game.log());
    }

    fn text(&mut self, person: &str) -> Option<String> {
        let (_, client) = self.plays(person);
        let answer = self.game.ask(&format!("writes {client}")).remove(0);
        let text = answer.strip_prefix("text ")?;
        Some(String::from_utf8(unhex(text)).unwrap())
    }

    /// Hours go by, in which everybody else does something.
    fn idles(&mut self, person: &str) -> String {
        let (name, client) = self.plays(person);
        let others = self.people.values().map(|(_, client)| *client);
        let others: Vec<u32> = others.filter(|other| *other != client).collect();
        let mut read = String::new();
        for _ in 0..IDLE {
            for other in &others {
                self.game.send(*other, "stand");
            }
            read += &self.game.see("hour").clients[&client].text();
        }
        if self.text(person).is_none() {
            // They leave the void on foot.
            self.says(person, "stand");
            self.game.see(&format!("place {name} {ROOM}"));
        }
        read
    }

    fn writes_elsewhere(&mut self, person: &str) -> String {
        let (name, client) = self.plays(person);
        self.game.see(&format!("place {name} {ELSEWHERE}"));
        // Whoever has to wait is made to do it all the same.
        let write = format!("do {name} {}", hex(b"write elsewhere"));
        let mut read = self.game.see(&write).clients[&client].text();
        read += &self.game.see("pulse").clients[&client].text();
        self.says(person, "@");
        self.game.see(&format!("place {name} {ROOM}"));
        read
    }

    fn leaves(&mut self, person: &str, way: Way) -> bool {
        let failed = self.failed();
        let is_shaped = self.is_shaped(person);
        let (name, client) = self.people.remove(person).unwrap();
        self.game.see(&match way {
            Way::HangsUp => format!("hangup {client}"),
            // A shape cannot quit.
            Way::Quits if !is_shaped => format!("do {name} {}", hex(b"quit")),
            Way::Quits | Way::IsGone => format!("gone {name}"),
            Way::Dies => format!("kill {name}"),
            Way::IsPurged => format!("ends {name} purge"),
        });
        for _ in 0..40 {
            let seen = self.game.see("pulse").clients;
            let stays = seen.get(&client).and_then(|client| client.state);
            if stays != Some(state::PLAYING) {
                if way != Way::HangsUp && stays.is_some() {
                    self.game.see(&format!("hangup {client}"));
                }
                return self.failed() > failed;
            }
        }
        panic!("{name} is still there after {way:?}");
    }

    fn end(self: Box<Self>) {
        self.game.end();
    }
}

impl Workshop for Cpp {
    fn open(&mut self) {
        self.starts();
    }

    fn number(&self) -> i64 {
        ROOM
    }

    fn elsewhere(&self) -> i64 {
        ELSEWHERE
    }

    fn allow(&mut self, person: &str, can: bool) {
        let turn = if can { "all" } else { "off" };
        let line = format!("wizset {turn} {}", self.people[person].0);
        self.says(GOD, &line);
    }

    fn edit(&mut self, person: &str, argument: &str) -> Told {
        let (name, _) = self.plays(person);
        let line = hex(format!("edit {argument}").as_bytes());
        let reply = self.game.see(&format!("do {name} {line}"));
        let after = self.game.see("pulse");
        let heard = |p: &&str| {
            let client = self.people[*p].1;
            let both = reply.clients[&client].text() + &after.clients[&client].text();
            assert!(both.matches(LOST).count() <= 1);
            both.contains(LOST)
        };
        BOTH.into_iter().filter(heard).collect()
    }

    fn leave(&mut self, person: &str) {
        // A different text begins and ends. The old one stays as it was.
        let (name, client) = self.plays(person);
        self.game.see(&format!("write {name} 12"));
        self.game.types(client, "@");
        assert!(self.text(person).is_none());
    }

    fn seen(&mut self) -> Seen {
        let mut to = None;
        let mut allowed = Told::new();
        let mut writes = Told::new();
        let mut description = Description::Gone;
        for p in BOTH {
            let name = &self.people[p].0;
            let answer = self.game.ask(&format!("doorway {name}"));
            let (can, writing) = answer[0].split_once(' ').unwrap();
            if can == "1" {
                allowed.insert(p);
            }
            if writing == "1" {
                writes.insert(p);
            }
            let text = match answer.get(1).map(String::as_str) {
                None => Description::Gone,
                Some("unwritten") => Description::Unwritten,
                Some(row) => Description::Written(unhex(row.strip_prefix("door ").unwrap())),
            };
            let target = answer.get(2).map(|row| row.parse::<i64>().unwrap());
            if p == BOTH[0] {
                description = text;
                to = target;
            } else {
                assert_eq!(description, text);
                assert_eq!(to, target);
            }
        }
        Seen {
            to,
            description,
            allowed,
            writes,
        }
    }
}
