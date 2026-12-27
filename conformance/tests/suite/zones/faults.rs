//! What was wrong with zones in the original server.

use std::path::PathBuf;
use std::process::Command;

use conformance::drive::Program;
use conformance::zones::small::{self, Zone};

use super::program;

/// The patched server with zones that have these commands, and live for so many hours.
struct Server {
    program: Program,
    lib: PathBuf,
}

impl Server {
    fn new(lifespan: i32, zones: &[&[&str]]) -> Server {
        let zone = |commands: &&[&str]| Zone {
            lifespan,
            mode: 1,
            can_be_swept: false,
            commands: commands.iter().map(|line| line.to_string()).collect(),
        };
        Self::with(&zones.iter().map(zone).collect::<Vec<_>>())
    }

    fn with(zones: &[Zone]) -> Server {
        let lib = small::write(zones);
        let mut program = Program::start(Command::new(program()).current_dir(&lib));
        program.lines("seed 1");
        program.lines("load");
        Server { program, lib }
    }

    /// Without the count of random numbers behind each line.
    fn does(&mut self, request: &str) -> Vec<String> {
        let lines = self.program.lines(request).into_iter();
        let bare = |line: String| line.split(" @").next().unwrap().to_owned();
        lines.map(bare).collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.lib.parent().unwrap());
    }
}

/// What a start says that resets a zone with these commands, and what is there then.
fn reset(commands: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut server = Server::new(1, &[commands]);
    (server.does("start"), server.does("state"))
}

/// Numbers that name nothing do nothing. The server read behind the end of what a monster wears, or of
/// the exits of a room, or stopped the game (patch 0129).
#[test]
fn a_reset_with_numbers_of_nothing_does_nothing() {
    for at in [-1, 18, 19, 20, 1000] {
        let (said, _) = reset(&["M 0 1 9 0", &format!("E 1 7 -1 {at}")]);
        let last = said.last().unwrap();
        if at == 18 {
            assert_eq!(last, "worn 7 18");
        } else {
            let complains = format!("log Cannot equip object: E 1 7 -1 {at}");
            assert_eq!(*last, complains);
        }
    }
    for exit in [-1, 6, 7, 1000] {
        let (said, _) = reset(&[&format!("D 0 0 {exit} 1")]);
        let complains = format!("log Setting non existent door in room: 0,{exit}");
        assert_eq!(said[1..], [complains]);
    }

    let count = |there: &[String], what: &str| {
        let lines = there.iter().filter(|line| line.starts_with(what));
        lines.count()
    };
    // A bag goes into the one that was there before, and not into itself.
    let (_, there) = reset(&["O 0 7 -1 0", "P 0 7 9 7", "P 0 7 9 7"]);
    assert_eq!(count(&there, "here item 7|"), 1, "{there:#?}");
    assert_eq!(count(&there, "in it item 7|"), 2, "{there:#?}");
    // Any number of something, which is -1.
    let (_, there) = reset(&["O 0 7 -1 0", "P 0 11 -1 7"]);
    assert_eq!(count(&there, "in it item 11|"), 1, "{there:#?}");
}

/// A god can reset the last zone by its number, too (patch 0130).
#[test]
fn a_god_can_reset_the_last_zone() {
    let mut server = Server::new(1, &[&[], &[], &[]]);
    server.does("start");
    server.does("player 0 0 1");
    assert_eq!(server.does("zreset 0 1"), ["reset 1 0"]);
    assert_eq!(server.does("zreset 0 2"), ["reset 2 0"]);
    assert_eq!(server.does("zreset 0 3"), Vec::<String>::new());
    server.does("player 0 10 1");
    assert_eq!(server.does("zreset 0"), ["reset 1 0"]);
    assert_eq!(server.does("zreset 0    "), ["reset 1 0"]);
    for refused in ["east", "+east", "-", "4294967297", "4294967295"] {
        let said = server.does(&format!("zreset 0 {refused}"));
        assert!(said.is_empty(), "{refused} reset {said:?}");
    }
    assert_eq!(server.does("zreset 0 +0"), ["reset 0 0"]);
    assert_eq!(server.does("zreset 0 1east"), ["reset 1 0"]);
    let all = ["reset 0 0", "reset 1 0", "reset 2 0"];
    assert_eq!(server.does("zreset 0 -1"), all);

    // A zone that can be swept, with room 0. No number wider than an int means it.
    let mut server = Server::with(&small::driven());
    server.does("start");
    server.does("reset 0");
    assert!(server.does("swapzone 4294967296").is_empty());
    assert!(
        server
            .does("swapzone 0")
            .iter()
            .any(|line| line.starts_with("cleans "))
    );
    // An active player prevents a sweep. After losing the link they stay in the Void.
    server.does("player 0 0 0");
    assert!(server.does("swapzone 0").is_empty());
    server.does("idle 0");
    let said = server.does("swapzone 0");
    assert_eq!(said.iter().filter(|s| s.starts_with("cleans ")).count(), 2);
    assert!(!said.iter().any(|s| s.starts_with("reset ")), "{said:?}");
    let status = server.does("zones");
    assert!(status[0].starts_with("zone 0 -1 1 "), "{status:?}");
}

/// Every number of hours is an age, and none is a mark for a zone that waits (patch 0131).
#[test]
fn a_zone_that_lives_for_999_hours_is_reset() {
    for lifespan in [997, 998, 999, 1000] {
        let mut server = Server::new(lifespan, &[&[]]);
        server.does("start");
        let mut hours = 0;
        while server
            .does("state")
            .iter()
            .all(|line| !line.starts_with("timer"))
        {
            server.does("hour");
            hours += 1;
            assert!(hours <= 1002, "a life of {lifespan} hours never ends");
        }
        assert_eq!(hours, lifespan + 2);
        assert_eq!(server.does("fire 0"), ["reset 0 0"]);
    }
}
