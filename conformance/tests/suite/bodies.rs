//! What becomes of a character's body when its player goes away: two clients that know the
//! password of one character do what players do, on the C++ server and in `game::session` at once,
//! and each walk has to be a way through the chart `spec/body/Body.tla`.
//!
//! What a walk says of the body, the saves and the menu comes from the C++ server. [`Both`] sees
//! to it that in Rust the same one controls the body or is at the menu, and that a body comes into
//! the game in the same room.

use conformance::compile::Build;
use conformance::repo;
use conformance::session::both::Both;
use conformance::session::{Game, PASSWORD, state};
use ephyra::gens;
use game::session::{At, Name};
use serde_json::{Value, json};

use crate::{cover, not_in_the_model, reaches};

const CHARACTER: &str = "zorbane";
/// The connections of the chart. One that has ended can come again.
const CONNS: [&str; 2] = ["c1", "c2"];

/// Where beginners start, which stays their home (`do_start`).
const HOME: i64 = 1800;
/// A room with a receptionist.
const INN: i64 = 3008;
/// Choice 4 of the cities.
const CITY: i64 = 3606;
const VOID: i64 = 1;

/// Every step of the chart.
const ACTIONS: [&str; 19] = [
    "Arrives",
    "TakesOverMenu",
    "ComesBack",
    "TakesOver",
    "StartsAgain",
    "StartsInACity",
    "NoCity",
    "LeavesMenu",
    "Types",
    "Saves",
    "WalksOut",
    "Quits",
    "Rents",
    "Dies",
    "Hour",
    "LosesLink",
    "LateEnd",
    "LateLine",
    "Crashes",
];

/// How things are for the character.
#[derive(Clone, Debug, Default, PartialEq)]
struct Now {
    body: &'static str,
    /// Which of [`CONNS`] controls it.
    by: Option<usize>,
    menu: Option<usize>,
    /// Those that the server has closed, and whose client is still there.
    late: Vec<usize>,
    kept: &'static str,
    /// If the body is in the game: whether its title is in no save, and who has given it since
    /// somebody took control.
    title: Option<(bool, Option<usize>)>,
    room: Option<i64>,
}

impl Now {
    fn is_out(&self) -> bool {
        self.body == "out"
    }

    fn json(&self) -> Value {
        let conn = |conn: Option<usize>| conn.map_or("None", |conn| CONNS[conn]);
        let late: Vec<&str> = self.late.iter().map(|late| CONNS[*late]).collect();
        let mut json = json!({
            "body": self.body,
            "by": conn(self.by),
            "menu": conn(self.menu),
            "late": late,
            "kept": self.kept,
        });
        if let Some((unsaved, did)) = self.title {
            json["unsaved"] = json!(unsaved);
            json["did"] = json!(conn(did));
        }
        json
    }
}

struct Walk {
    both: Both,
    /// The client of each connection.
    clients: [Option<u32>; 2],
    now: Now,
    /// The title when somebody took control the last time.
    before: Vec<u8>,
    lines: u32,
    trace: Vec<Value>,
}

impl Walk {
    fn new(both: Both) -> Walk {
        Walk {
            both,
            clients: [None; 2],
            now: Now::default(),
            before: Vec::new(),
            lines: 0,
            trace: Vec::new(),
        }
    }

    /// A character that has been in the game once, and is not one of the beginners any more,
    /// whose death is another.
    fn start_again(&mut self, seed: u64) {
        self.both.start_again(seed);
        self.clients = [None; 2];
        self.before.clear();
        self.lines = 0;
        self.comes(0);
        for line in ["y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "", "", "1"] {
            self.types(0, line);
        }
        self.both.game.ask(&format!("set {CHARACTER} level 20"));
        self.types(0, "quit");
        self.ends(0);
        self.now = self.look();
        self.trace = vec![json!({"state": self.now.json()})];
    }

    fn client(&self, conn: usize) -> u32 {
        self.clients[conn].expect("a connection")
    }

    fn pulse(&mut self) {
        self.both.pulse();
        self.both.compare_saves(&[CHARACTER]);
    }

    fn types(&mut self, conn: usize, line: &str) {
        self.both.send(self.client(conn), line.as_bytes());
        self.pulse();
    }

    /// Somebody new names the character.
    fn comes(&mut self, conn: usize) {
        self.clients[conn] = Some(self.both.connect("10.0.0.1"));
        self.pulse();
        self.types(conn, CHARACTER);
    }

    /// With the password, as far as the menu or the body.
    fn logs_in(&mut self, conn: usize) {
        self.comes(conn);
        self.types(conn, PASSWORD);
        if self.both.at(self.client(conn)) == Some(At::News) {
            self.types(conn, "");
        }
    }

    /// The client hangs up, whether or not the server has closed the connection.
    fn ends(&mut self, conn: usize) {
        self.both.hang_up(self.client(conn));
        self.pulse();
        self.clients[conn] = None;
    }

    fn look(&mut self) -> Now {
        let save = self.both.game.saved(CHARACTER);
        let seen = &self.both.seen;
        let conn = |client: u32| self.clients.iter().position(|c| *c == Some(client));
        // One that the server has closed is seen for the last time in that pulse.
        let is = |conn: &usize, state: Option<u8>| {
            let client = |client| seen.clients.get(&client).and_then(|client| client.state);
            self.clients[*conn].is_some_and(|there| client(there) == state)
        };
        let conns = 0..CONNS.len();
        let body = seen.bodies.first();
        Now {
            body: match body {
                None => "out",
                Some(body) if body.room != VOID => "room",
                Some(body) if body.pulled_from.is_some_and(|room| room != VOID) => "void",
                Some(_) => "limbo",
            },
            by: body.and_then(|body| body.by).map(|by| conn(by).unwrap()),
            menu: conns.clone().find(|conn| is(conn, Some(state::MENU))),
            late: conns.filter(|conn| is(conn, None)).collect(),
            kept: match save["where"].split_once(' ').unwrap().0 {
                room if room == INN.to_string() => "inn",
                _ => "home",
            },
            title: body.map(|body| {
                let saved = conformance::session::unhex(&save["title"]);
                let new = Some(&body.title).filter(|title| **title != self.before);
                let of = new.map(|title| {
                    let text = String::from_utf8_lossy(title).into_owned();
                    let of = CONNS.iter().position(|conn| text.contains(conn));
                    of.unwrap_or_else(|| panic!("{text:?} is nobody's title"))
                });
                (body.title != saved, of)
            }),
            room: body.map(|body| body.room),
        }
    }

    /// What the chart lets happen now, and to whom. What is rare comes up more than once.
    fn choices(&self) -> Vec<(&'static str, usize)> {
        let now = &self.now;
        let mut all = Vec::new();
        for conn in 0..CONNS.len() {
            if now.by == Some(conn) {
                let plays = ["Types", "Saves", "Quits", "LosesLink"];
                all.extend(plays.map(|action| (action, conn)));
                match now.body {
                    "room" => all.push(("Rents", conn)),
                    "limbo" => all.extend([("WalksOut", conn); 2]),
                    _ => all.push(("Types", conn)),
                }
            } else if now.menu == Some(conn) {
                let starts = ["StartsAgain", "StartsAgain", "StartsInACity", "LeavesMenu"];
                all.extend(starts.map(|action| (action, conn)));
            } else if now.late.contains(&conn) {
                all.extend(["LateLine", "LateEnd"].map(|action| (action, conn)));
            } else {
                let action = match (now.is_out(), now.by, now.menu) {
                    (true, _, None) => "Arrives",
                    (true, _, Some(_)) => "TakesOverMenu",
                    (false, None, _) => "ComesBack",
                    (false, Some(_), _) => "TakesOver",
                };
                all.extend([(action, conn); 2]);
            }
        }
        if !now.is_out() {
            all.extend([("Dies", 0), ("Hour", 0), ("Hour", 0)]);
        }
        all.push(("Crashes", 0));
        all
    }

    /// `conn` counts only for what one of them does.
    fn act(&mut self, action: &'static str, conn: usize) {
        let mut params = vec![CONNS[conn]];
        let mut done = action;
        match action {
            "Arrives" | "TakesOverMenu" => self.logs_in(conn),
            "ComesBack" | "TakesOver" => {
                let title = self.both.seen.bodies[0].title.clone();
                self.logs_in(conn);
                self.before = title;
            }
            "StartsAgain" => self.types(conn, "1"),
            "StartsInACity" => {
                self.types(conn, "6");
                self.types(conn, "4");
                if self.both.at(self.client(conn)) == Some(At::Menu) {
                    done = "NoCity";
                }
            }
            "LeavesMenu" => {
                if conn == 0 {
                    self.types(conn, "0");
                }
                self.ends(conn);
            }
            "Types" | "LateLine" => {
                self.lines += 1;
                self.types(conn, &format!("title of {} {}", CONNS[conn], self.lines));
            }
            "Saves" => self.types(conn, "save"),
            "WalksOut" => self.types(conn, "up"),
            "Quits" => self.types(conn, "quit"),
            "Rents" => {
                self.both.place(&name(), INN);
                self.types(conn, "rent");
            }
            "LosesLink" | "LateEnd" => self.ends(conn),
            "Dies" => {
                params.clear();
                self.both.take_out(&name(), "kill");
                self.pulse();
            }
            "Hour" => {
                params.clear();
                self.both.hour();
                self.both.compare_saves(&[CHARACTER]);
            }
            "Crashes" => {
                params.clear();
                self.both.crash();
                self.clients = [None; 2];
            }
            _ => panic!("no step {action}"),
        }
        if done.starts_with("StartsI") || done == "StartsAgain" {
            let body = self.both.seen.bodies.first();
            let body = body.unwrap_or_else(|| panic!("{}\n\n{done}: no body", self.both.story()));
            self.before = body.title.clone();
        }
        self.now = self.look();
        let mut state = self.now.json();
        if done.starts_with("StartsI") || done == "StartsAgain" {
            state["start"] = json!(match self.now.room {
                Some(HOME) => "home",
                Some(INN) => "inn",
                Some(CITY) => "city",
                room => panic!("starts in {room:?}"),
            });
        }
        cover(true, done);
        let mut line = json!({"action": done, "state": state});
        if !params.is_empty() {
            line["params"] = json!(params);
        }
        self.trace.push(line);
    }
}

fn name() -> Name {
    Name::saved(b"Zorbane".to_vec())
}

/// The first line that the chart does not allow.
fn refused(trace: &[Value]) -> Option<usize> {
    not_in_the_model("body/Body", &[], trace)
}

fn walk() -> Walk {
    Walk::new(Both::new(Game::start(Build::Normal)))
}

/// How a walk begins. What takes many steps comes up too rarely by itself: two walks in five begin
/// with a body that is pulled into the void and walks out, and two more with a character who has
/// rented a room, and so cannot start in a city.
fn beginning(seed: u64) -> Vec<(&'static str, usize)> {
    let mut steps = match seed % 5 {
        0 | 1 => vec![("Arrives", 0), ("StartsAgain", 0)],
        2 | 3 => vec![
            ("Arrives", 0),
            ("StartsAgain", 0),
            ("Rents", 0),
            ("LeavesMenu", 0),
            ("Arrives", 1),
            ("StartsInACity", 1),
        ],
        _ => Vec::new(),
    };
    if seed % 5 < 2 {
        // One more than `Patience` in the chart.
        steps.extend([("Hour", 0); 10]);
        steps.extend([("Types", 0), ("WalksOut", 0)]);
    }
    steps
}

/// Whatever two players with one character do, and the hours, and a crash.
#[test]
fn bodies_conform() {
    let mut walk = walk();
    let byte = || gens::int(0u8..=255);
    let steps = gens::vec((byte(), gens::int(1u8..=12))).len(10..=60);
    reaches(
        &ACTIONS,
        25,
        (gens::int(1u64..=1 << 40), steps),
        |(seed, steps)| {
            walk.start_again(seed);
            for (action, conn) in beginning(seed) {
                walk.act(action, conn);
            }
            for (choice, hours) in steps.iter() {
                let choices = walk.choices();
                let (action, conn) = choices[usize::from(*choice) % choices.len()];
                let times = if action == "Hour" { *hours } else { 1 };
                for _ in 0..times {
                    walk.act(action, conn);
                }
            }
            let line = refused(&walk.trace);
            let shown = line.map(|line| &walk.trace[line.saturating_sub(4)..line]);
            assert_eq!(line, None, "{shown:#?}\n{}", walk.both.story());
        },
    );
}

/// Somebody takes over, and the old connection still sends a line and then ends. The way through
/// it is kept in `spec/body/late_end.jsonl`, and both servers still go it.
#[test]
fn a_late_end_changes_nothing() {
    let mut walk = walk();
    walk.start_again(1);
    for (action, conn) in [
        ("Arrives", 0),
        ("StartsAgain", 0),
        ("Types", 0),
        ("TakesOver", 1),
        ("LateLine", 0),
        ("LateEnd", 0),
        ("Types", 1),
        ("Saves", 1),
        ("LosesLink", 1),
    ] {
        walk.act(action, conn);
    }
    assert_eq!(walk.trace, late_end());
    walk.both.game.end();
}

fn late_end() -> Vec<Value> {
    let kept = repo().join("spec/body/late_end.jsonl");
    let kept = std::fs::read_to_string(kept).unwrap();
    let lines = kept.lines().map(|line| serde_json::from_str(line).unwrap());
    lines.collect()
}

/// The chart refuses each of these at the step that is wrong, whatever comes after it.
#[test]
fn wrong_bodies_are_rejected() {
    let right = late_end();
    assert_eq!(refused(&right), None);
    let wrong = |action: &str, conn: &str, what: &str, value: Value| {
        let mut trace = right.clone();
        let is = |line: &Value| line["action"] == action && line["params"] == json!([conn]);
        let place = trace.iter().position(is).unwrap();
        assert_ne!(trace[place]["state"][what], value);
        trace[place]["state"][what] = value;
        let line = refused(&trace).map(|line| line - 1);
        assert_eq!(line, Some(place), "{action}: {what}");
    };
    // The end of the old connection takes the body from the new one, and the rest looks right.
    wrong("LateEnd", "c1", "by", json!("None"));
    // Its last line is carried out.
    wrong("LateLine", "c1", "did", json!("c1"));
    wrong("LateLine", "c1", "unsaved", json!(true));
    // Both have the body after taking over, or what the old one did is in no save.
    wrong("TakesOver", "c2", "late", json!([]));
    wrong("TakesOver", "c2", "unsaved", json!(true));
    // Nobody has rented.
    wrong("StartsAgain", "c1", "start", json!("inn"));
    // The body goes with the link.
    wrong("LosesLink", "c2", "body", json!("out"));
}
