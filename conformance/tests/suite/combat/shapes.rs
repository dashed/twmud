//! A player who is in the shape of a monster: what patches 0274 and 0276 mended.

use conformance::combat::number::{ACT_ISNPC, TYPE_HIT};
use conformance::combat::{Event, Server, Who};

use super::program;

/// Whose own body waits, and the shape that they have.
const OWN: Who = 0;
const SHAPE: Who = 1;

/// Two players, of whom the first is in another shape, which a monster, 3, follows.
fn in_a_shape() -> Server {
    let mut server = Server::new(program());
    server.set("room 0 0");
    for who in 0..4 {
        server.set("character 0");
        if [SHAPE, 3].contains(&who) {
            server.set(format_args!("be {who} body {ACT_ISNPC}"));
        }
    }
    server.set(format_args!("follow 3 {SHAPE}"));
    server.set(format_args!("be {OWN} listens 1"));
    server.set(format_args!("shape {SHAPE} {OWN}"));
    server
}

#[test]
fn who_kills_in_another_shape_gets_the_point() {
    let mut server = in_a_shape();
    server.set("be 2 hit 1");
    let killed = server.does(format_args!("damage {SHAPE} 2 60 {TYPE_HIT}"));
    assert!(killed.seen.characters[2].is_none());
    let says =
        |event: &Event| matches!(event, Event::Told(_, _, text) if text.contains("pkill point"));
    assert!(killed.events.iter().any(says), "{:?}", killed.events);
    assert_eq!(killed.seen.body(OWN).kills[0], 1);
}

/// The program of the zone gives them another life, so that they are there to be asked.
#[test]
fn whoever_is_killed_in_another_shape_has_it_counted() {
    let mut server = in_a_shape();
    server.set(format_args!("be {SHAPE} hit 1"));
    server.set(format_args!("be {OWN} dies 1"));
    let killed = server.does(format_args!("damage 2 {SHAPE} 60 {TYPE_HIT}"));
    assert!(killed.seen.characters[SHAPE].is_none());
    assert_eq!(killed.seen.body(OWN).kills[1], 1);
}

#[test]
fn whoever_dies_in_another_shape_reads_who_follows_no_longer() {
    let mut server = in_a_shape();
    let died = server.does(format_args!("die {SHAPE}"));
    let read = died.events.iter().filter_map(|event| match event {
        Event::Told(_, Some(OWN), text) => Some(text.as_str()),
        _ => None,
    });
    let read: Vec<_> = read.collect();
    let stops = read
        .iter()
        .filter(|text| text.contains("stops following you"));
    assert_eq!(stops.count(), 1, "{read:?}");
}
