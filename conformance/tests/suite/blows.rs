//! The numbers of a blow, in `rules::blows` and in the C++ server (`drive/combat.c`).

mod afar;
mod death;
mod killed;
mod round;
mod tables;
mod whole;
mod whom;

pub(crate) use whole::palm_reader;

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::blow::plays_deaths;
use conformance::combat::number::ACT_ISNPC;
use conformance::combat::{Event, Server};
use conformance::compile::{Build, driver};
use rules::blows::Landing;

fn server() -> Server {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    let mut server = Server::new(PROGRAM.get_or_init(|| driver("combat", Build::Normal)));
    plays_deaths(&mut server);
    server
}

/// `TYPE_UNDEFINED`: nothing is known of it, and nothing helps against it.
const OF_NO_KIND: i64 = -1;

/// Two people, 0 and 1, in a room.
fn two_people(server: &mut Server) {
    // The room is a street.
    for request in ["new", "room 0 1", "character 0", "character 0"] {
        server.set(request);
    }
}

/// Two of the sixty numbers make a blow worse, if it does anything.
#[test]
fn blows_land_as_in_the_server() {
    let mut server = server();
    for damage in [0, 1, 2, 7, 50] {
        for number in 1..=60 {
            two_people(&mut server);
            for who in 0..2 {
                server.set(format_args!("be {who} body {ACT_ISNPC}"));
            }
            server.set("be 1 hit 1000");
            server.set(format_args!("choices {}", number - 1));
            let after = server.does(format_args!("damage 0 1 {damage} {OF_NO_KIND}"));
            let landing = Landing::drawn(number, damage);
            let lost = 1000 - after.seen.body(1).hit;
            assert_eq!(
                lost,
                i64::from(landing.damage(damage)),
                "{damage}, {number}"
            );
            let said = |what: &str| {
                let is_it =
                    |event: &Event| matches!(event, Event::Act { text, .. } if text.contains(what));
                after.events.iter().any(is_it)
            };
            let read = match (said("double damage"), said("$CRcritical")) {
                (false, false) => Landing::Plain,
                (false, true) => Landing::Critical,
                (true, false) => Landing::Severe,
                (true, true) => panic!("both at once: {damage}, {number}"),
            };
            assert_eq!(read, landing, "{damage}, {number}");
        }
    }
}
