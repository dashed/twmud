//! One exit's description, the live editors, the command permissions
//! and what the connections hear. A reply is read after every action.
//! Only our name for each writer and the last step are kept here.

use std::collections::BTreeSet;

use conformance::steps;
use serde_json::{Value, json};

use super::{GOD, Server};

pub(super) const BOTH: [&str; 2] = ["ann", "ben"];
pub(super) const LOST: &str = "You have nothing left to write on.";

pub(super) type Told = BTreeSet<&'static str>;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Description {
    Gone,
    Unwritten,
    Written(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub to: Option<i64>,
    pub description: Description,
    pub allowed: Told,
    pub writes: Told,
}

pub(super) trait Workshop: Server {
    fn open(&mut self);
    fn edit(&mut self, person: &str, argument: &str) -> Told;
    fn allow(&mut self, person: &str, can: bool);
    fn leave(&mut self, person: &str);
    fn number(&self) -> i64;
    fn elsewhere(&self) -> i64;
    fn seen(&mut self) -> Seen;
}

fn read(server: &mut dyn Workshop, told: Told, changed: Told) -> Value {
    let now = server.seen();
    json!({
        "here": now.description != Description::Gone,
        "written": matches!(now.description, Description::Written(_)),
        "writes": now.writes,
        "allowed": now.allowed,
        "told": told,
        "changed": changed,
    })
}

pub(super) fn drive(mut server: Box<dyn Workshop>, wrong: bool) {
    let mut last = Value::Null;
    steps::serve(|step| {
        let Some((action, args)) = step else {
            server.open();
            for p in BOTH {
                server.comes(p, &format!("prop{p}"));
                server.allow(p, false);
            }
            server.edit(GOD, "exit north -1");
            let next = format!("exit north {}", server.number());
            server.edit(GOD, &next);
            last = read(&mut *server, Told::new(), Told::new());
            return (true, last.clone());
        };
        let was = server.seen();
        // Keep the planted difference to the owner and the notice.
        let skipped = wrong
            && action == "replace"
            && args[0] == "true"
            && !was.writes.is_empty()
            && was.description == Description::Unwritten;
        let mut told = Told::new();
        let mut changed = Told::new();
        let p = || BOTH.into_iter().find(|p| *p == args[0]).unwrap();
        match action {
            "allow" => server.allow(p(), args[1] == "true"),
            "begin" => {
                told = server.edit(p(), "exdsc north");
                if was.description == Description::Gone || !was.allowed.contains(p()) {
                    assert!(told.is_empty());
                    assert_eq!(was, server.seen());
                    return (false, last.clone());
                }
            }
            "retarget" => {
                if was.writes.is_empty() {
                    return (false, last.clone());
                }
                let to = if was.to == Some(server.number()) {
                    server.elsewhere()
                } else {
                    server.number()
                };
                assert_ne!(was.to, Some(to));
                told = server.edit(GOD, &format!("exit north {to}"));
                let now = server.seen();
                assert_eq!(now.to, Some(to));
                assert_eq!(now.description, was.description);
                assert_eq!(now.writes, was.writes);
            }
            "replace" => {
                let remains = args[0] == "true";
                // The planted fault retargets the same exit instead of
                // replacing it. The old writer must have been told.
                if !skipped {
                    told = server.edit(GOD, "exit north -1");
                }
                if remains {
                    let next = format!("exit north {}", server.number());
                    told.extend(server.edit(GOD, &next));
                }
            }
            "leave" | "line" | "memory" if !was.writes.contains(p()) => {
                return (false, last.clone());
            }
            "memory" => {
                if server.says(p(), ".m").contains(LOST) {
                    told.insert(p());
                }
                assert_eq!(server.seen().description, was.description);
            }
            "leave" => {
                server.leave(p());
                assert_eq!(server.seen().description, was.description);
            }
            "line" => {
                let ends = args[1] == "true";
                let blank = ends && was.description == Description::Unwritten;
                let line = match (blank, ends) {
                    (true, _) => "@",
                    (_, true) => "lamp@",
                    _ => "lamp",
                };
                if server.says(p(), line).contains(LOST) {
                    told.insert(p());
                }
                let now = server.seen().description;
                if now != was.description {
                    let mut text = match was.description {
                        Description::Gone => panic!("a writer has an exit"),
                        Description::Unwritten => Vec::new(),
                        Description::Written(text) => text,
                    };
                    if !blank {
                        text.extend_from_slice(b"lamp");
                    }
                    if !ends {
                        text.extend_from_slice(b"\n\r");
                    }
                    assert_eq!(now, Description::Written(text));
                    changed.insert(p());
                }
            }
            _ => panic!("no such action {action}"),
        }
        if matches!(action, "replace" | "begin") && !skipped {
            assert!(!matches!(
                server.seen().description,
                Description::Written(_)
            ));
        }
        last = read(&mut *server, told, changed);
        (true, last.clone())
    });
    server.end();
}
