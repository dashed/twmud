//! The same histories with a browser client. The page and the relay talk over pipes here.
//! The servers still take exactly one pulse at a time.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Sender, channel};

use conformance::compare::{History, Record, Side, with_pages};
use conformance::server::{Client, Page};
use serde_json::{Value, json};
use spock_trace::{Spec, Trace};

use super::{BANK, BESIDE_THE_TRAP, GROCER, PAWNSHOP};

struct Tab {
    child: Child,
    replies: BufReader<ChildStdout>,
    seen: Sender<Value>,
}

impl Tab {
    fn open(seen: Sender<Value>) -> Tab {
        let mut child = Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../runner/tests/story.mjs"
            ))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the page");
        let replies = BufReader::new(child.stdout.take().unwrap());
        Tab {
            child,
            replies,
            seen,
        }
    }

    fn send(&mut self, request: Value) -> Vec<String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut reply = String::new();
        assert_ne!(self.replies.read_line(&mut reply).unwrap(), 0, "page ended");
        let mut result: Value = serde_json::from_str(&reply).unwrap();
        for seen in result["seen"].as_array().unwrap() {
            self.seen.send(seen.clone()).unwrap();
        }
        serde_json::from_value(result["sent"].take()).unwrap()
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let end = self.child.wait();
        if !std::thread::panicking() {
            assert!(end.expect("the page ended").success());
        }
    }
}

impl Page for Tab {
    fn receives(&mut self, messages: Vec<String>) -> Vec<String> {
        self.send(json!({"messages": messages}))
    }

    fn types(&mut self, line: &str) -> String {
        let mut sent = self.send(json!({"line": line}));
        assert_eq!(sent.len(), 1);
        sent.pop().unwrap()
    }
}

/// Only the complete panels from the two actual connections. The first
/// one ends in the middle of a room. No time spent on the page counts
/// towards measuring how long the other player had to wait.
pub(crate) fn after_drop(first: &Client, next: &Client, from: i64, to: i64) {
    let (seen, observations) = channel();
    let mut tab = Tab::open(seen);
    let mut rooms = |client: &Client, reconnect: bool| {
        let messages: Vec<_> = client
            .gmcp
            .iter()
            .map(|message| tw::telnet::page::message('G', std::str::from_utf8(message).unwrap()))
            .collect();
        let reply = tab.send(json!({"messages": messages, "reconnect": reconnect}));
        assert!(reply.is_empty());
        observations
            .try_iter()
            .filter(|v| v["kind"] == "room")
            .collect::<Vec<_>>()
    };
    let before = rooms(first, false);
    let after = rooms(next, true);
    let last = before.last().unwrap();
    let back = after.first().unwrap();
    assert_eq!(last["num"], from);
    assert_eq!(back["num"], to);
    let stored = last["map"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["num"] == from)
        .unwrap();
    let restored = back["map"].as_array().unwrap();
    assert!(
        restored.contains(stored),
        "the previous place was forgotten"
    );
    assert!(
        restored
            .iter()
            .any(|r| r["num"] == to && r["name"] == back["label"]["name"])
    );
}

/// Each of these histories has one player at the page. Other clients still use plain text.
pub(super) fn record(history: &History, side: &Side) -> (Record, Vec<Value>) {
    if !history.players.iter().any(|player| player.gmcp) {
        return (conformance::compare::record(history, side), Vec::new());
    }
    let (seen, heard) = channel();
    let result = with_pages(history, side, |_| Some(Box::new(Tab::open(seen.clone()))));
    drop(seen);
    (result, heard.into_iter().collect())
}

pub(super) fn check(name: &str, there: &[Value], events: &[Value]) {
    // The page sees the same sequence even if one read includes both
    // the last room of a character and the menu after the death.
    assert!(
        there == events,
        "the page received different events in {name}"
    );
    let want = match name {
        "deaths" | "daylight" | "trade" => "Propann",
        "bodies" => "Propcid",
        _ => return,
    };
    let of = |kind: &'static str| events.iter().filter(move |v| v["kind"] == kind);
    let answers = json!([
        r#"GCore.Hello {"client":"tw web","version":"1"}"#,
        r#"GCore.Supports.Set ["Char 1","Room 1"]"#,
    ]);
    assert_eq!(of("offers").count(), 1);
    assert_eq!(of("offers").next().unwrap()["replies"], answers);
    let echo = of("typed").map(|v| v["echo"].as_bool().unwrap());
    assert!(echo.take(3).eq([true, false, true]));
    let names = of("character").map(|v| v["name"].as_str().unwrap());
    let dies = matches!(name, "deaths" | "daylight");
    assert!(names.eq(std::iter::repeat_n(want, 1 + usize::from(dies))));
    assert!(of("appearance").count() >= of("character").count());
    assert!(of("vitals").count() > 1);
    assert_eq!(of("died").count(), usize::from(dies));
    if dies {
        let maps: Vec<_> = events
            .iter()
            .filter(|v| v["kind"] == "room" || v["kind"] == "died")
            .take(3)
            .collect();
        let [first, next, died] = maps[..] else {
            panic!("where did the character die?");
        };
        assert_eq!(first["num"], BESIDE_THE_TRAP);
        let lit = name == "daylight";
        assert_eq!(next["num"], json!(lit.then_some(374)));
        assert_eq!(died["kind"], "died");
        assert_eq!(died["num"], 374);
        let room = died["map"]
            .as_array()
            .unwrap()
            .iter()
            .find(|room| room["num"] == 374);
        if lit {
            let at = room.expect("the visible trap is on the map");
            assert_eq!(at["note"], "You died here.");
            assert_eq!(at["danger"], true);
        } else {
            assert!(room.is_none(), "an unseen death supplied a place");
        }
        assert!(of("menu").count() >= 2, "the menu after the death");
        let death_at = events.iter().position(|v| v["kind"] == "died").unwrap();
        let menu = &events[death_at + 1];
        assert_eq!(menu["kind"], "menu");
        assert_eq!(
            menu["label"],
            json!({"zone":"", "name":"Not in the game", "exits":""})
        );
        if !lit {
            assert_eq!(
                next["label"],
                json!({"zone":"", "name":"You cannot see where you are", "exits":""})
            );
        }
        let spec = Spec::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/death.spock"),
            Some("the_map_may_wait"),
        );
        spec.assert_conforms(&death(first, next, died, false));
        spec.assert_diverges(&death(first, next, died, true));
    } else if name == "bodies" {
        // Cid asks for a score before, during and after the shapes. If the
        // points just changed, the updated meters follow the text.
        assert_eq!(of("score").count(), 6);
        for (at, score) in events
            .iter()
            .enumerate()
            .filter(|(_, v)| v["kind"] == "score")
        {
            let last = events[..at].iter().rfind(|v| v["kind"] == "vitals");
            let next = events.get(at + 1).filter(|v| v["kind"] == "vitals");
            assert!(
                last.into_iter()
                    .chain(next)
                    .any(|v| v["shown"] == score["read"]),
                "the meters disagree with {score}"
            );
        }
    } else if name == "trade" {
        // city_with replaces every way out of these rooms.
        for (room, exits) in [(BANK, "down"), (GROCER, "up, down"), (PAWNSHOP, "up, down")] {
            let shown = of("room")
                .find(|v| v["num"] == room)
                .expect("a stop on the trade route");
            let here = shown["map"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["num"] == room)
                .unwrap();
            assert_eq!(shown["label"]["exits"], format!("Exits: {exits}"));
            assert_eq!(shown["label"]["name"], here["name"]);
            // The map keeps a shorter zone name than the panel may show.
            let zone = shown["label"]["zone"].as_str().unwrap().trim();
            let saved = here["zone"].as_str().unwrap();
            assert!(zone.starts_with(saved));
            assert_eq!(zone.is_empty(), saved.is_empty());
        }
    }
}

/// Rooms 0 and 1 are the room west of the trap and the trap itself. Only a
/// numbered Room.Info can place one. Char.Died still names an unseen room.
fn death(first: &Value, next: &Value, died: &Value, wrong: bool) -> Trace {
    let seen = |map: &Value, invert: bool| {
        let project = |field: &str, change: bool| {
            let places = map[field].as_array().unwrap();
            [BESIDE_THE_TRAP, 374]
                .iter()
                .enumerate()
                .filter(|(room, number)| places.contains(&json!(number)) ^ (change && *room == 1))
                .map(|(room, _)| room)
                .collect::<Vec<_>>()
        };
        json!({"mapped": project("rooms", false), "marked": project("marked", invert)})
    };
    let trace = Trace::new();
    trace.init(json!({}));
    trace.step("pulse", (), json!({}));
    trace.step("hears", (), seen(first, false));
    trace.step("moves", [1], json!({}));
    trace.step("dies", (), json!({"at": "None"}));
    if next["num"].is_null() {
        assert_eq!(seen(first, false), seen(next, false));
    } else {
        trace.step("hears", (), seen(next, false));
    }
    trace.step("hears", (), seen(died, wrong));
    trace.step("hears", (), json!({"news": []}));
    trace
}
