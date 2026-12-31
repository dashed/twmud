//! Only in-memory openings, arrivals, name replies, writes and clocks.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use conformance::compile::{Build, driver};
use conformance::land::{Character, Land, Room};
use conformance::movement::flag::ACT_ISNPC;
use conformance::telling::{Event, Ours, Scene};
use game::calendar::UnixTime;
use game::session::{Addresses, Door, Newcomers, Sessions};
use game::who::startup;
use serde_json::json;
use server::host::who::{Check, Pass, Visitor};
use server::host::{Host, Line, NameReply, Read};

enum Nobody {}

impl Line for Nobody {
    fn read(&mut self, _: usize) -> Read {
        match *self {}
    }

    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match *self {}
    }
}

#[derive(Clone, Default)]
struct Trace {
    calls: Rc<RefCell<String>>,
    reply: Rc<RefCell<Vec<u8>>>,
}

impl Trace {
    fn note(&self, text: &str) {
        self.calls.borrow_mut().push_str(text);
    }

    fn record(&self, game: &mut Ours<'_>) {
        for event in game.happened() {
            let Event::Log(line) = event else {
                panic!("an unexpected game event");
            };
            self.note(&format!("log {line};"));
        }
        let bytes = self.reply.take();
        self.note(
            &String::from_utf8(bytes)
                .unwrap()
                .replace('\n', "\\n")
                .replace('\r', "\\r"),
        );
    }
}

struct Visit(Trace);

impl Visitor for Visit {
    fn send(&mut self, text: &[u8]) {
        self.0.reply.borrow_mut().extend_from_slice(text);
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.0.note("hang up;");
    }
}

struct Memory<'a> {
    which: &'a str,
    first: bool,
    slow: bool,
    waiting: Option<Sender<Option<Vec<u8>>>>,
    trace: Trace,
}

impl Host for Memory<'_> {
    type Line = Nobody;
    type Visitor = Visit;

    fn alarm(&mut self) -> bool {
        false
    }

    fn accept_who(&mut self, _: Pass) -> io::Result<Option<(Visit, Vec<u8>)>> {
        self.trace.note("poll;");
        let first = std::mem::take(&mut self.first);
        if first && self.which == "idle" {
            return Ok(None);
        }
        self.trace.note("accept;");
        if first && self.which == "retry" {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(Some((Visit(self.trace.clone()), b"192.0.2.17".to_vec())))
    }

    fn close_who(&mut self, _: Pass) {
        self.trace.note("close;");
    }

    fn accept(&mut self) -> io::Result<Option<(Nobody, Vec<u8>)>> {
        panic!("an ordinary game admission");
    }

    fn lookup(&mut self, from: &[u8]) -> Option<NameReply> {
        self.trace.note("ask;");
        assert_eq!(from, b"192.0.2.17");
        let (send, receipt) = std::sync::mpsc::channel();
        if self.slow {
            self.waiting = Some(send);
        } else {
            answer(send);
        }
        Some(NameReply::new(receipt))
    }
}

fn answer(send: Sender<Option<Vec<u8>>>) {
    send.send(Some(b"caller.example".to_vec())).unwrap();
}

fn scene(retry: bool) -> Scene {
    let names = ["Ann", "Bob", "Cid", "Dee", "Eve", "Fay", "Gus", "Hal"];
    let mut people = names.map(|name| Character {
        room: Some(0),
        name: name.into(),
        words: name.into(),
        level: 40,
        position: 8,
        ..Character::default()
    });
    people[1].trust = 1;
    people[2].trust = 1;
    people[2].flags = 1 << 24;
    people[3].invisible = 1;
    people[4].body = ACT_ISNPC;
    // Cid and Fay hide their rank. Only Bob counts as a god.
    people[5].trust = 8;
    people[5].flags = 1 << 24;
    people[6].trust = 1;
    people[6].invisible = 1;
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: people.into(),
            ..Land::default()
        },
        connections: (0..7).filter(|_| retry).map(Some).collect(),
        writing: if retry { vec![0] } else { Vec::new() },
        ..Scene::default()
    }
}

fn ours(which: &str, waits: u64) -> String {
    let slow = waits != 0;
    let visit = spock_trace::Trace::new();
    visit.init(json!({}));
    let trace = Trace::default();
    let options = server::options::Options::read(["1025".into()]).unwrap();
    assert_eq!(options.address, std::net::Ipv4Addr::LOCALHOST);
    let ports = startup::open(
        options.port,
        |line| trace.note(&format!("log {line};")),
        |number| {
            trace.note(&format!("open {number};"));
            Ok::<_, ()>(number)
        },
    );
    assert_eq!(ports.unwrap(), (1025, 1026));
    let mut host = Memory {
        which,
        first: true,
        slow,
        waiting: None,
        trace: trace.clone(),
    };
    let door = Door {
        locked: false,
        newcomers: Newcomers::Welcome,
        nobody_yet: true,
        passwords: true,
        lawful: false,
    };
    let mut sessions = Sessions::new(door, vec![], Addresses::default());
    let after = scene(false);
    let mut waited = 0;
    let scene = scene(which == "retry");
    let mut game = Ours::new(&scene);
    let mut check = Check::opened();
    let turns = if which == "end" { 0 } else { 8 };
    for pass in 0..turns {
        trace.note("|");
        if pass == 1 && which == "retry" {
            let _ = sessions.slownames();
        }
        let now = UnixTime(100 + pass / 3);
        check.before_wait(now, &mut host, &mut game, |_, address, host| {
            sessions.hostname(address, |ip| host.lookup(ip))
        });
        trace.record(&mut game);
        let record = |step: &str, waited: u64| {
            let seen = trace.calls.borrow();
            visit.step(
                step,
                (),
                json!({
                    "polls": seen.matches("poll;").count(),
                    "answers": seen.matches("Players : ").count(),
                    "waits": waited,
                }),
            );
        };
        match (which, pass) {
            ("idle", 0) => record("idle", 0),
            ("retry", 0) => record("refused", 0),
            ("queued", 0) => record("reply", 0),
            ("retry", 1) if !slow => record("reply", 0),
            _ => (),
        }
        if let Some(send) = host.waiting.take() {
            // C++ cannot admit or lose a player while it waits for the name.
            // Rust can. All the links are gone at the next poll that second.
            let mut gone = Ours::new(&after);
            waited = 1;
            record("pending", waited);
            while waited < waits {
                check.before_wait(now, &mut host, &mut gone, |_, _, _| unreachable!());
                trace.record(&mut gone);
                waited += 1;
                record("pending", waited);
            }
            answer(send);
            check.before_wait(now, &mut host, &mut gone, |_, _, _| unreachable!());
            trace.record(&mut gone);
            record("reply", waited);
        }
    }
    assert_eq!(waited, waits);
    for _ in 0..2 {
        check.finish(&mut host, &mut game);
        trace.record(&mut game);
        let seen = trace.calls.borrow();
        visit.step(
            "finish",
            (),
            json!({
                "polls": seen.matches("poll;").count(),
                "answers": seen.matches("Players : ").count(),
                "closes": seen.matches("close;").count(),
            }),
        );
    }
    spock_trace::Spec::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/first_wait.spock"),
        Some("startup"),
    )
    .check(&visit)
    .unwrap_or_else(|e| panic!("{which}, {waited} waits: {e}"));
    assert!(sessions.bodies().is_empty());
    trace.calls.take()
}

#[test]
fn the_first_wait() {
    // Hold the real reply for the shortest delay that breaks the faulty model.
    let reports = conformance::spock::check("spec/first_wait.spock").unwrap();
    let fault = reports
        .iter()
        .find(|r| r["model"] == "bug_polls_while_waiting")
        .unwrap();
    let last = fault["trace"].as_array().unwrap().last().unwrap();
    let waits = last["state"]["waits"].as_u64().unwrap();
    assert_eq!(waits, 2);
    let binary = driver("whod_start", Build::Normal);
    for which in ["end", "idle", "queued", "retry"] {
        let expected = conformance::drive::Program::new(&binary).ask(which);
        assert_eq!(ours(which, 0), expected, "{which}");
        if which == "retry" {
            // Ann is writing. Invisible Dee and Gus, the monster and
            // the disconnected player add nothing to either count.
            assert!(expected.contains("Players : 3     Gods : 1"));
            assert_eq!(ours(which, waits), expected, "waiting for a name");
        }
    }
    conformance::inventory::behavior::shows_behaviors(
        "pulse::whod::the_first_wait",
        &[conformance::inventory::behavior::Observation::paired(
            "client",
            "who list on the next port",
            "pulse::whod::the_first_wait",
            "whod:port_plus_one",
            "whod_connect",
            "Players=3;Gods=1",
            "Players=3;Gods=1",
        )],
    );
}
