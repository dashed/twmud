//! What somebody is, has and does: `game::oneself::score` must show what `show_score` in the server's
//! own act.info.c shows.

use conformance::movement::flag::{ACT_IMMORTAL, ACT_POLYSELF, ACT_SHIFTER, AFF_BLIND};

use super::looking::{does, shown};
use super::oneself::some_own;
use super::*;
use crate::shapes::takes_shape;

const ACT_IT: i64 = 1 << 17;
const ACT_STEED: i64 = 1 << 21;
const PLR_WIMPY: i64 = 1 << 7;
const FIGHTING: i64 = 7;
const MOUNTED: i64 = 9;

/// Those from the hit points on, and dexterity: `APPLY_*`.
const CHANGES: [i64; 8] = [2, 9, 12, 13, 14, 17, 18, 19];

const SEEN: [(&str, &str); 26] = [
    ("it", "You are IT"),
    ("it, in color", "\x1b[35mYou are IT"),
    ("drunk", "intoxicated"),
    ("hungry", "hungry"),
    ("thirsty", "thirsty"),
    ("of one class", " a level "),
    ("of many classes", "a multiclass player"),
    ("a god", ", an immortal"),
    ("a god who is nothing", "You are a."),
    ("a god who is a coder", " coder"),
    ("levels", "Your levels"),
    ("as hard to hit as they can be", "to 20) -100"),
    ("dead", "umm, dead"),
    ("asleep", "sound asleep"),
    ("standing", "standing."),
    ("fighting", "fighting"),
    ("fighting somebody unseen", " someone"),
    ("fighting nobody", "absolutely nothing"),
    ("riding", "riding on "),
    ("nowhere", "absolutely nowhere"),
    ("brave", "brave adventurer"),
    ("a coward", "You are a coward."),
    ("a coward at some hit points", "will flee at"),
    ("a monster", ""),
    ("in another form", ""),
    ("a coward in another form", ""),
];

fn some_case(g: &mut Source) -> Scene {
    let is_player = g.bool_with(0.7);
    let classes = |g: &mut Source| match g.int(0..4) {
        0 => 0,
        1 => 1 << g.int(0..11),
        2 => 1 << g.int(0..11) | 1 << g.int(0..11),
        _ => g.int(0..1 << 11),
    };
    let behind = !is_player && g.bool_with(0.6);
    // No monster is a coward but of its kind.
    let choices = [PLR_COLOR, PLR_WIMPY];
    let choices = &choices[..if is_player || behind { 2 } else { 1 }];
    // What is known of titles ends with that of the first level that no mortal has.
    let who = Character {
        body: match is_player {
            true => some_of(g, &[ACT_IT], 0.2),
            false => ACT_ISNPC | some_of(g, &[ACT_IT, ACT_IMMORTAL, ACT_SHIFTER, ACT_STEED], 0.2),
        },
        name: (*g.pick(&["Alia", "$CRAlia$CN", "a $n of %s"])).into(),
        trust: if is_player {
            *g.pick(&[0, 0, 0, 1, 10])
        } else {
            0
        },
        classes: if is_player { classes(g) } else { 0 },
        flags: some_of(g, choices, 0.6),
        affected: some_of(g, &[AFF_BLIND, AFF_DETECT_INVISIBLE], 0.2),
        level: *g.pick(&[1, 2, 20, 50, 99, 126]),
        // A save can hold any.
        sex: *g.pick(if is_player {
            &[0, 1, 2, 3, -1]
        } else {
            &[0, 1, 2]
        }),
        position: *g.pick(&[0, 1, 2, 3, 4, 5, 6, FIGHTING, FIGHTING, 8, MOUNTED, 10, 11]),
        hit_points: Some(g.int(1..=5_000)),
        own: is_player.then(|| some_own(g)),
        ..somebody("Alia")
    };
    let other = Character {
        affected: some_of(g, &[AFF_INVISIBLE], 0.4),
        ..somebody(g.pick(&["Borin", "$CGBorin"]))
    };
    let mut characters = vec![who, other];
    let who = if behind { 2 } else { 0 };
    if behind {
        characters.push(Character {
            classes: classes(g),
            level: characters[0].level,
            trust: *g.pick(&[0, 0, 7]),
            // What a player has chosen goes along: every change of shape in the server does this.
            flags: characters[0].flags,
            own: Some(some_own(g)),
            ..somebody("Cora")
        });
        characters.swap(0, 2);
        takes_shape(&mut characters, 0, 2, None);
    }
    match characters[who].position {
        FIGHTING if g.bool_with(0.7) => characters[who].opponent = Some(1),
        MOUNTED => characters[who].mount = Some(1),
        _ => (),
    }
    let mut scene = scene(characters);
    let worn = |g: &mut Source, slot| Thing {
        place: Place::Worn(who, slot),
        effects: (0..g.int(0..=3))
            .map(|_| (*g.pick(&CHANGES), g.int(-20..=20)))
            .collect(),
        ..thing("ring", "a ring")
    };
    scene.land.items = vec![worn(g, 1), worn(g, 2)];
    scene.land.ask_monsters();
    scene.connections = vec![Some(1), Some(who)];
    scene
}

#[test]
fn everybody_reads_the_same_score() {
    let mut server = Server::new(program());
    reaches(
        &SEEN.map(|(outcome, _)| outcome),
        2_000,
        some_case,
        |scene| {
            server.lay_out(&scene);
            let mut ours = Ours::new(&scene);
            let who = scene.connections[1].unwrap();
            let events = shown(&mut server, &mut ours, &does(who, "score", ""));
            let read: Vec<_> = events
                .iter()
                .flat_map(|event| match event {
                    Event::Read(reader, text) if *reader == who => text.as_bytes(),
                    _ => panic!("nobody else reads anything"),
                })
                .copied()
                .collect();
            let read = String::from_utf8_lossy(&read);
            let body = scene.land.characters[who].body;
            for (outcome, text) in SEEN {
                let is_shape = body & ACT_POLYSELF != 0;
                let seen = match outcome {
                    "a monster" => body & ACT_ISNPC != 0 && !is_shape,
                    "in another form" => is_shape,
                    "a coward in another form" => is_shape && read.contains("You are a coward."),
                    "fighting somebody unseen" => read.contains("fighting") && read.contains(text),
                    _ => read.contains(text),
                };
                cover(seen, outcome);
            }
        },
    );
}
