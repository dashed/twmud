//! Where people and things are: `game::looking::whereabouts` must show what `do_where` in the server's
//! own act.info.c shows.

use super::looking::{does, shown, some_sight};
use super::*;

const SEEN: [(&str, &str); 16] = [
    ("who plays", "Players:"),
    ("in another body", "In body of "),
    ("only for gods", "Only gods can"),
    ("nothing of that name", "Couldn't find"),
    ("several", "[ 2] "),
    ("with somebody unseen", "ed by someone"),
    ("on the floor", "- A road ["),
    ("in somebody's hand", "- carried by "),
    ("on somebody", "- equipped by "),
    ("people and things", ""),
    ("a monster's number", "ed by 1."),
    ("in a bag", "- in a "),
    ("one with what it is in", ""),
    ("by a mortal", ""),
    ("in another zone", ""),
    ("all of a kind", ""),
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    asks: Vec<Say>,
}

fn some_case(g: &mut Source) -> Case {
    let mut scene = some_sight(g);
    for room in &mut scene.land.rooms {
        room.is_swept = false;
        room.zone = g.bool().into();
    }
    for who in &mut scene.land.characters[1..] {
        if g.bool_with(if who.body & ACT_ISNPC == 0 { 0.9 } else { 0.2 }) {
            who.invisible = g.int(3..=10);
        }
    }
    // Most stand beside whoever asks. Those who are with nobody may be elsewhere.
    let with = |who: &Character| [who.mount, who.opponent];
    let people = scene.land.characters.iter();
    let taken: Vec<_> = people.flat_map(with).flatten().collect();
    for (n, who) in scene.land.characters.iter_mut().enumerate().skip(1) {
        let is_alone = with(who) == [None, None] && !taken.contains(&n);
        if is_alone && who.room.is_some() && g.bool_with(0.7) {
            who.room = Some(g.int(0..=scene.land.rooms.len() - 1));
        }
    }
    let people = scene.land.characters.iter().enumerate();
    let players = people.filter(|(_, who)| who.body & ACT_ISNPC == 0 && who.room.is_some());
    let players: Vec<_> = players.map(|(n, _)| n).collect();
    for thing in &mut scene.land.items {
        thing.of_a_kind = g.bool_with(0.3);
        // The words mean somebody too.
        if g.bool_with(0.15) {
            (thing.words, thing.name) = ("horse toy".into(), "a toy horse".into());
        }
        // Most have been given to whoever asks.
        if matches!(thing.place, Place::Carried(0)) && !players.is_empty() && g.bool_with(0.7) {
            thing.place = Place::Carried(*g.pick(&players));
        }
    }
    let asks = &mut scene.land.characters[0];
    if !asks.is_monster() && g.bool() {
        asks.trust = *g.pick(&[1, 1, 7, 8, 10]);
    }
    let words =
        "horse guard alia borin zed lady sword bag lamp plate nobody chest bottle paper trap";
    let words: Vec<_> = words.split(' ').collect();
    let ask = |g: &mut Source| {
        let word = *g.pick(&words);
        let ask = match g.int(0..=9) {
            0..=1 => String::new(),
            2 => (*g.pick(&["1", "1", "2", "1x", "0", "4294967297", "4294967295"])).into(),
            3..=5 => {
                let counts = [
                    "1.",
                    "1.",
                    "1.",
                    "2.",
                    "2.",
                    "3.",
                    "0.",
                    "2x.",
                    "4294967295.",
                ];
                let count = *g.pick(&counts);
                format!("{count}{word}")
            }
            6 => (*g.pick(&["2.", "x.guard", ".guard", "sword long", "horse ", "1.2.bag"])).into(),
            _ => word.into(),
        };
        does(0, "where", &format!("{}{ask}", *g.pick(&["", " ", "  "])))
    };
    Case {
        asks: (0..8).map(|_| ask(g)).collect(),
        scene,
    }
}

fn note(case: &Case, say: &Say, events: &[Event]) {
    let Say::Do(does) = say else {
        return;
    };
    let read: String = events
        .iter()
        .filter_map(|event| match event {
            Event::Read(0, text) => Some(String::from_utf8_lossy(text.as_bytes())),
            _ => None,
        })
        .collect();
    let typed = String::from_utf8_lossy(does.argument.as_bytes())
        .trim()
        .to_owned();
    let asks = &case.scene.land.characters[0];
    let found = !read.contains("Couldn't find") && !read.contains("Only gods");
    let one = typed.starts_with(|c: char| c.is_ascii_digit());
    let asked = typed.strip_prefix("1.").unwrap_or(&typed);
    for (outcome, text) in SEEN {
        let seen = match outcome {
            "one with what it is in" => {
                found && one && typed.contains('.') && read.lines().count() > 2
            }
            "people and things" => read.contains("a small horse ") && read.contains("a toy horse "),
            "by a mortal" => found && asks.trust == 0,
            "in another zone" => {
                let is_there = |who: &Character| {
                    let zone = |room: usize| case.scene.land.rooms[room].zone;
                    let names = String::from_utf8_lossy(who.words.as_bytes()).into_owned();
                    let is_meant = names.split(' ').any(|name| name == asked);
                    is_meant && who.room.is_some_and(|room| zone(room) != zone(0))
                };
                asks.trust == 0 && case.scene.land.characters.iter().any(is_there)
            }
            "all of a kind" => found && one && !typed.contains('.'),
            _ => read.contains(text),
        };
        cover(seen, outcome);
    }
}

/// Everybody reads the same, whoever asks and whatever for.
#[test]
fn everybody_and_everything_is_where_the_server_says() {
    let mut server = Server::new(program());
    reaches(
        &SEEN.map(|(outcome, _)| outcome),
        1_000,
        some_case,
        |case| {
            server.lay_out(&case.scene);
            let mut ours = Ours::new(&case.scene);
            for say in &case.asks {
                let events = shown(&mut server, &mut ours, say);
                note(&case, say, &events);
            }
        },
    );
}
