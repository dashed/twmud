//! What patch 0284 mended: whoever takes something from each monster that they kill, without asking for
//! it, takes it from what this one has left. And what falls off somebody who dies.

use conformance::blow::HUMAN;
use conformance::combat::number::{
    ACT_ISNPC, ACT_SCAVENGER, ITEM_ARMOR, PLR_AUTOGOLD, PLR_AUTOLOOT, TYPE_HIT, TYPE_RANGEWEAPON,
};
use conformance::combat::{Answer, Event, Server, What};
use game::effects::race;

use super::program;

/// Where the second monster dies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dies {
    Here,
    NextDoor,
}

/// The things of the two monsters, and the corpse of the first, with its gold.
const OF_THE_FIRST: What = 0;
const OF_THE_SECOND: What = 1;
const CORPSE: What = 3;

/// Two monsters, 2 and 3, each with a thing and with gold. Another one, 1, kills the first. Then
/// somebody, 0, kills the second, who is of this race.
fn kills_the_second(looter: &[String], race: i16, dies: Dies) -> Answer {
    let mut server = Server::new(program());
    for request in ["room 0 0", "room 0 0", "exit 0 1 1 0", "exit 1 3 0 0"] {
        server.set(request);
    }
    for who in 0..4 {
        let next_door = who == 3 && dies == Dies::NextDoor;
        server.set(format_args!("character {}", usize::from(next_door)));
    }
    for who in 1..4 {
        server.set(format_args!("be {who} body {ACT_ISNPC}"));
    }
    for (thing, who) in [(OF_THE_FIRST, 2), (OF_THE_SECOND, 3)] {
        server.set(format_args!("item {ITEM_ARMOR} 0 0 0 0 0 10 1"));
        server.set(format_args!("loose {thing}"));
        server.set(format_args!("carry {thing} {who}"));
        server.set(format_args!("be {who} hit 1"));
        server.set(format_args!("be {who} gold {}", 10 * who));
    }
    server.set(format_args!("be 3 race {race}"));
    server.set("be 0 loots 1");
    let first = server.does(format_args!("damage 1 2 60 {TYPE_HIT}"));
    assert_eq!(first.seen.thing(OF_THE_FIRST).within, Some(CORPSE));
    looter.iter().for_each(|request| server.set(request));
    let killed = server.does(match dies {
        Dies::Here => format!("damage 0 3 60 {TYPE_HIT}"),
        Dies::NextDoor => format!("missile 0 3 60 {TYPE_RANGEWEAPON}"),
    });
    assert!(killed.seen.characters[3].is_none());
    let left = killed.seen.thing(OF_THE_FIRST).within;
    assert_eq!(left, Some(CORPSE), "nobody opens the corpse of the first");
    killed
}

fn takes_all() -> String {
    format!("be 0 flags {PLR_AUTOLOOT}")
}

#[test]
fn whoever_loots_takes_what_this_death_has_left() {
    let carries = format!("carry {CORPSE} 0");
    for (race, looter) in [
        // Dust, with the text of the undead, and a corpse beside it.
        (race::HEAVEN, vec![takes_all()]),
        (race::UNDEAD, vec![takes_all()]),
        (race::GOLEM, vec![takes_all()]),
        // The corpse that is in their hands comes first for the word.
        (HUMAN, vec![takes_all(), carries]),
    ] {
        let killed = kills_the_second(&looter, race, Dies::Here).seen;
        assert_eq!(killed.thing(OF_THE_SECOND).by, Some(0), "of race {race}");
        assert_eq!(killed.body(0).gold, [30, 0], "of race {race}");
    }
}

/// Whoever takes only gold did so only from what is called a corpse: a monster that gathers it, and a
/// player who has asked for that.
#[test]
fn whoever_gathers_gold_finds_it_in_dust() {
    let monster = format!("be 0 body {}", ACT_ISNPC | ACT_SCAVENGER);
    let player = format!("be 0 flags {PLR_AUTOGOLD}");
    for gathers in [monster, player] {
        for race in [HUMAN, race::UNDEAD, race::HEAVEN, race::ELEMENTAL] {
            let killed = kills_the_second(std::slice::from_ref(&gathers), race, Dies::Here).seen;
            assert_eq!(killed.body(0).gold, [30, 0], "{gathers}, of race {race}");
            let left = killed.thing(OF_THE_SECOND);
            assert!(
                left.by.is_none() && left.within.is_some(),
                "{gathers}: they take nothing else"
            );
        }
    }
}

/// Whoever kills from the next room is not where the corpse is, and another one that is there is not
/// for them.
#[test]
fn nobody_loots_from_the_next_room() {
    let killed = kills_the_second(&[takes_all()], HUMAN, Dies::NextDoor);
    assert_eq!(killed.seen.body(0).gold, [0, 0]);
    assert!(killed.seen.body(0).carried.is_empty());
    let says = "You do not see or have the corpse.\n\r";
    let reads = |event: &&Event| matches!(event, Event::Told(_, Some(0), text) if text == says);
    assert_eq!(killed.events.iter().filter(reads).count(), 1);
}

/// What patch 0197 mended: in the text of this one piece, the place for the name was misspelt.
#[test]
fn an_ear_is_the_ear_of_somebody() {
    let mut server = Server::new(program());
    server.set("room 0 0");
    server.set("character 0");
    server.set("character 0");
    server.set(format_args!("be 1 body {ACT_ISNPC}"));
    server.set("be 1 hit 1");
    // That a piece falls off is drawn from 1 to 20, and which of the 21 from 0 to 20.
    server.set(format_args!("choices {}", ["18"; 60].join(" ")));
    let killed = server.does(format_args!("damage 0 1 60 {TYPE_HIT}")).seen;
    let mut things = killed.items.iter().flatten();
    let ear = things.find(|thing| thing.name == "ear");
    let lies = "$CmBody1's bloody severed ear is here.$CN";
    assert_eq!(ear.map(|ear| ear.long.as_str()), Some(lies));
}
