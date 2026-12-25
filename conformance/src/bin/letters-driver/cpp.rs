//! The C++ server, through the program that `SESSION` names (`drive/session.c`).
//!
//! That a file cannot be written, and that the server dies between two of them, is the work of
//! interpose/fileops.c.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use conformance::session::{Game, PASSWORD, state};

use super::{ENOUGH, Fault, File, LEVEL, PEOPLE, ROOM, SILENT, Server, full};

pub struct Cpp {
    game: Game,
    /// Those who play.
    clients: BTreeMap<String, u32>,
}

/// From the folder of the server.
fn path(file: File<'_>) -> String {
    let folder = |name: &str| name[..1].to_owned();
    match file {
        File::Save(person) => {
            let name = full(person);
            format!("players.d/{}/{name}", folder(&name))
        }
        File::Letters(person) => {
            let name = full(person);
            format!("mail/{}/{name}.mail", folder(&name))
        }
    }
}

impl Cpp {
    pub fn new() -> Cpp {
        let program = std::env::var_os("SESSION").expect("SESSION is not set");
        let game = Game::recorded_of(program.into(), "prop");
        for letter in 'a'..='z' {
            fs::create_dir_all(game.lib().join(format!("mail/{letter}"))).unwrap();
        }
        Cpp {
            game,
            clients: BTreeMap::new(),
        }
    }

    fn path(&self, file: File<'_>) -> PathBuf {
        self.game.lib().join(path(file))
    }

    /// They stand at the menu.
    fn logs_in(&mut self, person: &str) -> u32 {
        let (client, _) = self.game.connect("10.0.0.1");
        self.game.see("pulse");
        for line in [&full(person), PASSWORD] {
            self.game.types(client, line);
        }
        self.types_until(client, "", state::MENU);
        client
    }

    fn types_until(&mut self, client: u32, line: &str, wanted: u8) {
        for _ in 0..5 {
            if self.game.types(client, line).state == Some(wanted) {
                return;
            }
        }
        panic!("client {client} does not come to {wanted}");
    }

    fn hangs_up(&mut self, client: u32) {
        self.game.see(&format!("hangup {client}"));
        self.game.see("run 5");
    }
}

impl Server for Cpp {
    fn resets(&mut self) {
        for person in PEOPLE {
            let _ = fs::remove_file(self.path(File::Letters(person)));
        }
        // Nobody is counted twice, and nobody has a character.
        self.stops();
        self.game.start_again(1);
    }

    fn stops(&mut self) {
        self.game.crash();
        self.clients.clear();
    }

    fn makes(&mut self, person: &str) {
        let client = self.game.make(&full(person));
        self.hangs_up(client);
    }

    fn deletes(&mut self, person: &str) {
        let client = self.logs_in(person);
        // The server closes the connection with the last answer that it wants.
        for line in ["5", PASSWORD, "yes", "y"] {
            self.game.send(client, line);
            self.game.see("pulse");
        }
        self.hangs_up(client);
    }

    fn comes(&mut self, person: &str) {
        let client = self.logs_in(person);
        self.types_until(client, "1", state::PLAYING);
        let name = full(person);
        self.game.see(&format!("place {name} {ROOM}"));
        self.game.see(&format!("set {name} level {LEVEL}"));
        self.game.see(&format!("set {name} gold {ENOUGH}"));
        self.clients.insert(person.to_owned(), client);
    }

    fn leaves(&mut self, person: &str) {
        let client = self.clients.remove(person).expect("they play");
        self.types_until(client, "quit", state::MENU);
        self.hangs_up(client);
    }

    fn gets(&mut self, person: &str, kind: i32) {
        self.game.see(&format!("give {} {kind}", full(person)));
    }

    fn is_silenced(&mut self, person: &str, is_silent: bool) {
        let room = if is_silent { SILENT } else { ROOM };
        self.game.see(&format!("place {} {room}", full(person)));
    }

    /// Also if they had to wait before the server took the line.
    fn says(&mut self, person: &str, line: &str) -> String {
        let client = self.clients[person];
        self.game.see("pulse");
        self.game.send(client, line);
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&client).expect("connected").text();
            if !text.trim().is_empty() {
                return text;
            }
        }
        panic!("no answer to {line}\n{}", self.game.log());
    }

    fn dies_of(&mut self, person: &str, line: &str) {
        let client = self.clients[person];
        assert!(self.game.dies_of(client, line), "it has outlived {line}");
        self.clients.clear();
    }

    fn set_fault(&mut self, fault: Fault<'_>) {
        self.game.see(&match fault {
            Fault::None => "disk works -".to_owned(),
            Fault::Fails(file) => format!("disk fails {}", path(file)),
            Fault::Kills(file) => format!("disk kills {}", path(file)),
        });
    }

    fn has(&mut self, person: &str) -> Vec<i32> {
        let name = full(person);
        let bodies = self.game.ask("bodies");
        let mut lines = bodies
            .iter()
            .map(|line| line.split(' ').collect::<Vec<_>>());
        // is NAME PLAYER SHAPE CLIENT OWN INTO THINGS
        let line = lines.find(|line| line[1].eq_ignore_ascii_case(&name));
        let line = line.unwrap_or_else(|| panic!("{name} is not there: {bodies:?}"));
        let kinds = line[7].split(',').filter_map(|kind| kind.parse().ok());
        kinds.collect()
    }

    fn file(&self, file: File<'_>) -> Option<Vec<u8>> {
        fs::read(self.path(file)).ok()
    }

    fn end(self: Box<Self>) {
        self.game.end();
    }
}
