//! Two players log in, make, take over, leave and delete two characters in a random order on a
//! real server. `everystate conform` checks each recording against spec/login/Login.tla.
//!
//! A recording says what a player did and what the screen then showed. Where the server should
//! have gone is left to the spec.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::side_by_side;
use conformance::compile::Build;
use conformance::repo;
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;
use serde_json::{Value, json};

/// How many servers, and how many walks one after another on each.
const SERVERS: u64 = 3;
const WALKS: u64 = 5;
const STEPS: usize = 60;

/// What the end of the screen says about where a connection is, in the spec's words.
const PROMPTS: [(&str, &str); 16] = [
    ("PRESS RETURN: ", "motd"),
    ("wish to be known? ", "name"),
    ("Name: ", "name"),
    ("what IS it, then? ", "name"),
    ("Enter Password:", "takeover"),
    ("Password: ", "password"),
    ("(Y/N)? ", "confirm_name"),
    ("Give me a password for ", "new_password"),
    ("1) ", "making"),
    ("Too many attempts.", "refused"),
    ("file cannot be read.", "refused"),
    ("Pick one: ", "menu"),
    ("Enter a new password: ", "change_password"),
    ("really wish to delete", "confirm_delete"),
    ("Reconnecting.", "playing"),
    ("watch your back!", "playing"),
];

const SEATS: [&str; 2] = ["you", "other"];

#[derive(Default)]
struct Seat {
    client: Option<Client>,
    at: &'static str,
    name: &'static str,
    /// The password of the character this connection has loaded, which may be older than the
    /// one in the save file.
    password: Option<String>,
}

struct Table<'a> {
    world: &'a World,
    connect: &'a dyn Fn() -> Client,
    /// Makes the names of this walk's characters its own.
    letter: char,
    seats: [Seat; 2],
    /// The password in each save file.
    saved: HashMap<&'static str, String>,
    passwords: usize,
    trace: Vec<Value>,
}

fn start(world: &World, build: Build) -> Server<'_> {
    let mut server = world.launch(build, |command| {
        if build == Build::Port {
            assert!(Path::new(command.get_program()).ends_with("rust-server"));
            // pace.c waits a full interval after the work of each turn.
            // Catching up after a long monster turn can starve the clients.
            command.env("PACE_SPACED", "1");
        }
        World::hurry(command, 10_000);
    });
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    server
}

impl<'a> Table<'a> {
    fn new(world: &'a World, connect: &'a dyn Fn() -> Client, letter: char) -> Table<'a> {
        let mut table = Table {
            world,
            connect,
            letter,
            seats: Default::default(),
            saved: HashMap::new(),
            passwords: 0,
            trace: Vec::new(),
        };
        table.seats.iter_mut().for_each(|s| s.at = "closed");
        table
            .trace
            .push(json!({"state": {"at": table.at(), "saved": []}}));
        table
    }

    fn at(&self) -> Value {
        json!({SEATS[0]: self.seats[0].at, SEATS[1]: self.seats[1].at})
    }

    fn new_password(&mut self) -> String {
        self.passwords += 1;
        format!("pass{}", self.passwords)
    }

    /// Send a line and read the screen until it shows where this connection is now.
    fn say(&mut self, seat: usize, line: &str) {
        let seat = &mut self.seats[seat];
        let client = seat.client.as_mut().unwrap();
        client.send(line);
        let start = Instant::now();
        seat.at = loop {
            if client.closed {
                break "closed";
            }
            let texts = PROMPTS.map(|(text, _)| text);
            if let Some((i, _)) = client.wait_for(&texts, Duration::from_millis(100)) {
                if PROMPTS[i].1 != "motd" {
                    break PROMPTS[i].1;
                }
                // Acknowledge the message of the day as soon as it arrives.
                // The walk is at the menu only once it sees the menu prompt.
                client.send("");
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no known prompt after {line:?}:\n{}\n{}",
                tail(&client.transcript(), 12),
                tail(&self.world.log(), 5)
            );
        };
    }

    /// Has the server closed the other connection? It does that before it answers this one.
    fn look_at_other(&mut self, seat: usize, patience: Duration) {
        let other = &mut self.seats[1 - seat];
        if let Some(client) = &mut other.client
            && !client.is_open(patience)
        {
            other.at = "closed";
        }
    }

    /// Wait for the departure reported by close_socket and the Rust
    /// sessions. A failed read can be earlier than this change of state.
    fn drop_link(&mut self, seat: usize) {
        let seen = |world: &World| {
            let log = world.log();
            [
                "Losing descriptor without char.",
                "Losing player: ",
                "Closing link to: ",
            ]
            .map(|line| log.matches(line).count())
            .iter()
            .sum::<usize>()
        };
        let before = seen(self.world);
        self.seats[seat].client = None;
        let start = Instant::now();
        while seen(self.world) == before {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the broken link of a player at {} went unseen:\n{}",
                self.seats[seat].at,
                tail(&self.world.log(), 12),
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        self.seats[seat].at = "closed";
    }

    /// Is this connection asked for the password of a character that has no save any more?
    fn save_is_gone(&self, seat: usize) -> bool {
        let seat = &self.seats[seat];
        let asked = matches!(seat.at, "password" | "takeover");
        asked && seat.password.is_some() && !self.saved.contains_key(seat.name)
    }

    /// Take one of the steps open to a player at this prompt, and record it.
    fn step(&mut self, g: &mut Source, seat: usize) {
        let from = self.seats[seat].at;
        let loaded = self.seats[seat].password.clone();
        let mut choices = match from {
            "closed" => vec!["Connect"],
            "name" => vec!["GiveName"; 4],
            "password" | "takeover" if self.save_is_gone(seat) => vec![],
            "password" => vec!["RightPassword", "WrongPassword", "WrongPassword"],
            "takeover" if loaded.is_some() => {
                vec!["RightTakeoverPassword", "WrongTakeoverPassword"]
            }
            "takeover" => vec!["WrongTakeoverPassword"],
            "confirm_name" => vec!["SayYes", "SayYes", "SayYes", "SayNo"],
            "new_password" => vec!["ChoosePassword"; 4],
            "making" => vec!["FinishMaking"; 4],
            "menu" => vec![
                "EnterGame",
                "EnterGame",
                "EnterGame",
                "AskNewPassword",
                "AskDelete",
                "AskDelete",
            ],
            "change_password" => vec!["ChangePassword"; 4],
            "confirm_delete" => vec!["DeleteCharacter", "KeepCharacter", "KeepCharacter"],
            "playing" => vec!["LeaveGame"],
            _ => vec![],
        };
        if from != "closed" {
            choices.push("HangUp");
        }
        let action = *g.pick(&choices);
        self.act(action, seat, g.pick(&["ann", "bob"]));
    }

    fn act(&mut self, action: &str, seat: usize, name: &'static str) {
        let mut params = vec![SEATS[seat]];
        let mine = self.seats[seat].name;
        let loaded = self.seats[seat].password.clone();
        match action {
            "Connect" => {
                let client = (self.connect)();
                self.seats[seat] = Seat {
                    client: Some(client),
                    at: "name",
                    ..Seat::default()
                };
            }
            "GiveName" => {
                params.push(name);
                self.seats[seat].name = name;
                self.seats[seat].password = self.saved.get(name).cloned();
                // Ann and Bob alone are names of monsters, which the server refuses.
                self.say(seat, &format!("prop{name}{}", self.letter));
            }
            "SayYes" => self.say(seat, "yes"),
            "SayNo" => self.say(seat, "no"),
            "WrongPassword" | "WrongTakeoverPassword" => self.say(seat, "wrong"),
            "RightPassword" | "RightTakeoverPassword" => {
                // The one in the save now, which may have changed since the name was typed.
                let right = self.saved[mine].clone();
                self.say(seat, &right);
                self.seats[seat].password = Some(right);
            }
            "ChoosePassword" | "ChangePassword" => {
                let password = self.new_password();
                let client = self.seats[seat].client.as_mut().unwrap();
                client.send(&password);
                client.expect("retype password: ");
                self.say(seat, &password);
                if action == "ChangePassword" {
                    self.saved.insert(mine, password.clone());
                }
                self.seats[seat].password = Some(password);
            }
            "FinishMaking" => {
                self.seats[seat].client.as_mut().unwrap().make();
                self.seats[seat].at = "menu";
                self.saved.insert(mine, loaded.unwrap());
            }
            "EnterGame" => self.say(seat, "1"),
            "LeaveGame" => {
                self.say(seat, "quit");
                self.saved.insert(mine, loaded.unwrap());
            }
            "AskNewPassword" => self.say(seat, "4"),
            "AskDelete" => self.say(seat, "5"),
            "DeleteCharacter" => {
                self.say(seat, "yes");
                self.saved.remove(mine);
            }
            "KeepCharacter" => self.say(seat, "no"),
            // Whatever password they type for a character that was deleted meanwhile, the
            // server says that it cannot read it, and hangs up.
            "HangUp" if self.save_is_gone(seat) => self.say(seat, "any"),
            // After too many attempts, the next line closes the connection.
            "HangUp" if self.seats[seat].at == "refused" => self.say(seat, ""),
            "HangUp" if self.seats[seat].at == "menu" => self.say(seat, "0"),
            "HangUp" => self.drop_link(seat),
            _ => panic!("no such step: {action}"),
        }
        let taken_over = action == "RightTakeoverPassword";
        self.look_at_other(
            seat,
            Duration::from_millis(if taken_over { 200 } else { 2 }),
        );
        self.trace
            .push(json!({"action": action, "params": params, "state": {"at": self.at()}}));
    }

    /// Leave the server to the next walk.
    fn finish(mut self) -> Vec<Value> {
        for seat in 0..2 {
            if self.seats[seat].at != "closed" {
                self.drop_link(seat);
            }
        }
        self.trace
    }
}

/// The exit status and the report of `everystate conform` for the patched server.
fn conform(dir: &Path, trace: &[Value]) -> (Option<i32>, String) {
    let spec = repo().join("spec/login");
    let lines: Vec<String> = trace.iter().map(Value::to_string).collect();
    fs::write(dir.join("run.jsonl"), lines.join("\n") + "\n").unwrap();
    let output = Command::new("everystate")
        .args(["conform", "-trace"])
        .arg(dir.join("run.jsonl"))
        .arg("-config")
        .arg(spec.join("Recording.cfg"))
        .arg(spec.join("Login.tla"))
        .current_dir(dir)
        .output()
        .expect("run everystate: this test needs it on the PATH");
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn steps(world: &World, connect: impl Fn() -> Client, seed: u64) -> Vec<Value> {
    let g = &mut Source::new(seed, 30);
    let mut table = Table::new(world, &connect, (b'a' + (seed % WALKS) as u8) as char);
    for _ in 0..STEPS {
        let seat = g.index(2);
        table.step(g, seat);
    }
    table.finish()
}

pub(super) fn walk(world: &World, connect: impl Fn() -> Client, seed: u64) -> Vec<Value> {
    let trace = steps(world, connect, seed);
    let (status, report) = conform(&world.root, &trace);
    let lines: Vec<String> = trace.iter().map(Value::to_string).collect();
    assert_eq!(
        status,
        Some(0),
        "walk {seed}:\n{report}\n{}",
        lines.join("\n")
    );
    trace
}

fn histories(first: u64, build: Build) -> Vec<Vec<Value>> {
    let world = World::for_client("login");
    let server = start(&world, build);
    let traces = (first..first + WALKS)
        .map(|seed| {
            if build == Build::Port {
                steps(&world, || server.connect(), seed)
            } else {
                walk(&world, || server.connect(), seed)
            }
        })
        .collect();
    server.stop();
    world.delete();
    traces
}

fn walks() -> Vec<Vec<Value>> {
    let jobs: Vec<Box<dyn FnOnce() -> Vec<Vec<Value>> + Send>> = (0..SERVERS)
        .map(|i| {
            Box::new(move || {
                let first = i * WALKS;
                std::thread::scope(|scope| {
                    let rust = scope.spawn(|| histories(first, Build::Port));
                    let traces = histories(first, Build::Normal);
                    // The reference traces passed the chart. Compare every
                    // step without launching the checker a second time.
                    let observed = rust.join().unwrap();
                    assert_eq!(observed.len(), traces.len());
                    for (offset, (got, expected)) in observed.iter().zip(&traces).enumerate() {
                        assert_eq!(got, expected, "Rust walk {}", first + offset as u64);
                    }
                    traces
                })
            }) as Box<_>
        })
        .collect();
    side_by_side(jobs).into_iter().flatten().collect()
}

/// Every step of the spec but two: the patched server has no master password to use, and
/// `FreeBodyLeaves` needs somebody who kills a body or takes it out.
const ACTIONS: [&str; 18] = [
    "AskDelete",
    "AskNewPassword",
    "ChangePassword",
    "ChoosePassword",
    "Connect",
    "DeleteCharacter",
    "EnterGame",
    "FinishMaking",
    "GiveName",
    "HangUp",
    "KeepCharacter",
    "LeaveGame",
    "RightPassword",
    "RightTakeoverPassword",
    "SayNo",
    "SayYes",
    "WrongPassword",
    "WrongTakeoverPassword",
];

#[test]
fn logins_conform() {
    let traces = walks();
    let lines = || traces.iter().flatten();
    let mut taken: BTreeMap<&str, usize> = ACTIONS.map(|action| (action, 0)).into();
    for action in lines().filter_map(|l| l["action"].as_str()) {
        *taken.get_mut(action).unwrap() += 1;
    }
    println!("{taken:?}");
    assert!(
        taken.values().all(|n| *n > 0),
        "a step not taken: {taken:?}"
    );
    let places: BTreeSet<&str> = lines()
        .flat_map(|l| SEATS.map(|s| l["state"]["at"][s].as_str().unwrap()))
        .collect();
    assert_eq!(places.len(), 12, "places reached: {places:?}");
}

/// The check can fail: these say that something else happened than what did.
#[test]
fn wrong_logins_are_rejected() {
    let world = World::for_client("login");
    let server = start(&world, Build::Normal);
    let connect = || server.connect();
    let mut table = Table::new(&world, &connect, 'a');
    for (action, seat) in [
        ("Connect", 0),
        ("GiveName", 0),
        ("SayYes", 0),
        ("ChoosePassword", 0),
        ("FinishMaking", 0),
        ("EnterGame", 0),
        ("Connect", 1),
        ("GiveName", 1),
        ("RightTakeoverPassword", 1),
        ("LeaveGame", 1),
    ] {
        table.act(action, seat, "ann");
    }
    let real = table.finish();
    server.stop();
    // The line that is no step of the spec, counted from 1.
    let refused = |trace: &[Value]| {
        let (status, report) = conform(&world.root, trace);
        assert!([Some(0), Some(20)].contains(&status), "{report}");
        let line = report.split_once("does not conform to Login: line ");
        let line = line.map(|(_, rest)| rest.split_once(' ').unwrap().0.parse().unwrap());
        assert_eq!(status == Some(20), line.is_some(), "{report}");
        line
    };
    assert_eq!(refused(&real), None);

    // The same wrong value in every look at the connection from there on: the recording agrees
    // with itself, and only the spec can say that the takeover was the first wrong step.
    let takeover = real.len() - 2;
    let mut both_play = real.clone();
    for line in &mut both_play[takeover..] {
        assert_eq!(line["state"]["at"]["you"], "closed");
        line["state"]["at"]["you"] = json!("playing");
    }
    assert_eq!(
        refused(&both_play),
        Some(takeover + 1),
        "a takeover that leaves both in the game"
    );
    let mut wrong_password = real.clone();
    wrong_password[takeover]["action"] = json!("WrongTakeoverPassword");
    assert_eq!(
        refused(&wrong_password),
        Some(takeover + 1),
        "a wrong password that works"
    );
    let mut no_password = real.clone();
    no_password.truncate(takeover);
    no_password[takeover - 1]["state"]["at"]["other"] = json!("playing");
    assert_eq!(
        refused(&no_password),
        Some(takeover),
        "a name that is enough"
    );
    world.delete();
}

/// What the server can say to a name that has no character yet.
const ANSWERS: [&str; 3] = ["(Y/N)? ", "Enter Password:", "file cannot be read."];

/// A name that someone else is making a character with is taken, but nothing is wrong with a
/// file: there is none.
#[test]
fn a_name_in_the_making_is_taken() {
    let world = World::for_client("making");
    let server = world.start();
    let (mut you, mut other) = (server.connect(), server.connect());
    you.send("propbob");
    you.expect("(Y/N)? ");
    other.send("propbob");
    let answer = other.wait_for(&ANSWERS, Duration::from_secs(5));
    assert_eq!(answer.map(|a| ANSWERS[a.0]), Some("Enter Password:"));
    server.stop();
    world.delete();
}

/// After "no" to "did I get that right", the name is free for someone else.
#[test]
fn a_refused_name_is_free_again() {
    let world = World::for_client("refused");
    let mut server = world.launch(Build::Sanitize, |command| {
        command.env("ASAN_OPTIONS", "halt_on_error=0:detect_leaks=0");
    });
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let before = world.sanitizer_reports();
    let (mut you, mut other) = (server.connect(), server.connect());
    let mut answers = Vec::new();
    for _ in 0..3 {
        you.send("propbob");
        answers.push(you.wait_for(&ANSWERS, Duration::from_secs(5)));
        you.send("no");
        you.expect("what IS it, then? ");
    }
    other.send("propbob");
    answers.push(other.wait_for(&ANSWERS, Duration::from_secs(5)));
    drop((you, other));
    assert_eq!(
        server.wait(Duration::from_secs(1)),
        None,
        "{}",
        tail(&world.log(), 30)
    );
    let mut reports = world.sanitizer_reports();
    reports.retain(|r| !before.contains(r));
    assert!(reports.is_empty(), "{reports:#?}");
    let answers: Vec<_> = answers.into_iter().map(|a| a.map(|a| a.0)).collect();
    assert_eq!(answers, [Some(0); 4], "in {ANSWERS:?}");
    server.stop();
    world.delete();
}
