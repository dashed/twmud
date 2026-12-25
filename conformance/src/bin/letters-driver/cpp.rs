//! The C++ server, through the program that `SESSION` names (`drive/session.c`).
//!
//! That a file cannot be written, and that the server dies between two of them, is the work of
//! interpose/fileops.c.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use conformance::session::{Game, PASSWORD, state};

use super::{ENOUGH, Fault, File, LEVEL, PEOPLE, ROOM, SILENT, Server, Sums, full};

/// The bank of the guilds.
const BANK: i64 = 2637;
/// What the log says of a file that could not be written, and that something is in two files.
const TOLD: [&str; 2] = ["Can't ", "In two files until "];

pub struct Cpp {
    game: Game,
    /// Those who play.
    clients: BTreeMap<String, u32>,
    /// How much of the log has been read.
    read: usize,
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
        File::Guilds => "guilds.dat".to_owned(),
    }
}

impl Cpp {
    /// The files whose paths have this in them can be refused, and kill the server.
    pub fn new(watched: &str) -> Cpp {
        let program = std::env::var_os("SESSION").expect("SESSION is not set");
        let game = Game::recorded_of(program.into(), watched);
        for letter in 'a'..='z' {
            fs::create_dir_all(game.lib().join(format!("mail/{letter}"))).unwrap();
        }
        Cpp {
            game,
            clients: BTreeMap::new(),
            read: 0,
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
        self.clients.insert(person.to_owned(), client);
    }

    fn is_rich(&mut self, person: &str) {
        let name = full(person);
        self.game.see(&format!("set {name} level {LEVEL}"));
        self.game.see(&format!("set {name} gold {ENOUGH}"));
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

    fn opens_guilds(&mut self, file: Option<&[u8]>) {
        if let Some(file) = file {
            fs::write(self.path(File::Guilds), file).unwrap();
        }
        self.game.ask("guilds");
    }

    fn is_customer(&mut self, person: &str) {
        let name = full(person);
        self.game.see(&format!("place {name} {BANK}"));
        self.game.see(&format!("set {name} assistant 1"));
    }

    fn has_now(&mut self, person: &str, sums: Sums) {
        let (name, Sums { gold, experience }) = (full(person), sums);
        self.game.see(&format!("set {name} gold {gold}"));
        self.game.see(&format!("set {name} exp {experience}"));
    }

    fn sums(&mut self, person: &str) -> Sums {
        let fields = self.game.ask(&format!("fields {}", full(person)));
        let field = |name: &str| {
            let mut values = fields.iter().filter_map(|line| line.split_once(' '));
            let value = values.find(|(field, _)| *field == name);
            value.expect("it is a field").1.parse().unwrap()
        };
        Sums {
            gold: field("gold"),
            experience: field("experience"),
        }
    }

    fn chest(&mut self) -> Sums {
        let has = self.game.ask("chest 1").remove(0);
        let (gold, experience) = has.split_once(' ').unwrap();
        Sums {
            gold: gold.parse().unwrap(),
            experience: experience.parse().unwrap(),
        }
    }

    fn hour(&mut self) {
        self.game.see("hour");
    }

    fn has_told(&mut self) -> bool {
        let log = self.game.log();
        let new = log.get(self.read..).unwrap_or(&log);
        let told = TOLD.iter().any(|words| new.contains(words));
        self.read = log.len();
        told
    }

    fn end(self: Box<Self>) {
        self.game.end();
    }
}
