//! Who plays: `game::who` must show what `do_who` in the server's own act.info.c shows.

use conformance::following::PLR_AFK;
use conformance::land::Own;
use conformance::movement::flag::PLR_STEALTH;
use conformance::telling::PLR_CONTINUOUS;

use super::looking::{does, shown};
use super::oneself::some_own;
use super::*;
use crate::shapes::takes_shape;

const PLR_PKILLER: i64 = 1 << 3;
const PLR_LOSER: i64 = 1 << 4;
const PLR_THIEF: i64 = 1 << 8;
const PLR_BUILDER: i64 = 1 << 15;
const PLR_LOGALL: i64 = 1 << 19;
const PLR_NOWIZ: i64 = 1 << 24;
const PLR_SHOW_DAM: i64 = 1 << 26;

const SEEN: [(&str, &str); 33] = [
    ("the title", "Players"),
    ("the list of gods", "God Version"),
    ("how a god asks", "[1]Ma"),
    ("how a mortal asks", "[-c] for"),
    ("a zone", "Zone Name"),
    ("where somebody is", " - "),
    ("a level", "50"),
    ("an ambassador", "AMBA"),
    ("a newbie helper", "HLPR"),
    ("the highest god", "*IMP"),
    ("a god without a position", "ADMN"),
    ("a guild", "G1"),
    ("the guild of a god", "IMMORTAL"),
    ("somebody who may be attacked", "*G"),
    ("unseen for some", "(I: "),
    ("wanted for losing", "(OPEN)"),
    ("wanted for killing", "(PKILLER)"),
    ("wanted for stealing", "(THIEF)"),
    ("away", "(AFK)"),
    ("shows damage", "(SD)"),
    ("writes", "(WRITING)"),
    ("no mortals", "visible heroes"),
    ("nobody", ": 0"),
    ("nobody for a god", "%)\n"),
    ("some for a god", "Number Listed"),
    ("half without a link", "(50%)"),
    ("idle", "Idle: "),
    ("levels", "Level:["),
    ("energy", "Mana:["),
    ("abilities", "[S:"),
    ("a builder", "(BLDR)"),
    ("a trust", "(T: "),
    ("in another shape", "a wolf ("),
];

/// Who asks: a mortal, a god and a shape, whose own body was there before it.
const OWN: usize = 2;
const WOLF: usize = 3;

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    asks: Vec<Say>,
}

fn some_player(g: &mut Source, name: &str, rooms: usize, trusts: &[i64]) -> Character {
    const FLAGS: [i64; 9] = [
        PLR_AFK,
        PLR_PKILLER,
        PLR_LOSER,
        PLR_THIEF,
        PLR_BUILDER,
        PLR_LOGALL,
        PLR_NOWIZ,
        PLR_SHOW_DAM,
        PLR_STEALTH,
    ];
    let trust = *g.pick(trusts);
    let office = match g.int(0..4) {
        _ if trust == 0 => 0,
        0 => 0,
        1 => 1 << g.int(6..=8),
        2 => 1 << g.int(0..=13),
        _ => g.int(0..1 << 14),
    };
    let titles = ["the brave", "", "$CRthe red$CN", "100% [of] $n"];
    Character {
        words: name.into(),
        name: name.into(),
        room: g.bool_with(0.95).then(|| g.int(0..rooms)),
        title: (*g.pick(&titles)).into(),
        trust,
        flags: some_of(g, &[PLR_COLOR], 0.5)
            | some_of(g, &[PLR_CONTINUOUS], 0.9)
            | some_of(g, &FLAGS, 0.12),
        affected: some_of(g, &[AFF_BLIND, AFF_INVISIBLE], 0.1),
        invisible: *g.pick(&[0, 0, 0, 1, 10]),
        classes: *g.pick(&[0, 1, 2, 16, 32, 128, 256, 1 << 10, 3, 1 | 16 | 256]),
        level: *g.pick(&[0, 1, 50, 50, 51, 60, 125]),
        guild: *g.pick(&[0, 1, 1, 1, 2, 25, 26, -1]),
        has_agreed: g.bool(),
        hit_points: Some(g.int(1..=5_000)),
        own: Some(Own {
            office,
            idle: *g.pick(&[0, 3, 48, 1_000]),
            ..some_own(g)
        }),
        ..somebody(name)
    }
}

fn some_case(g: &mut Source) -> Case {
    let rooms = g.int(1..=3);
    let monster = |words: &str, name: &str| Character {
        body: ACT_ISNPC,
        words: words.into(),
        ..somebody(name)
    };
    let trusts = [0, 0, 0, 1, 7, 10];
    let mut characters = vec![
        some_player(g, "Ann", rooms, &[0]),
        some_player(g, "Gee", rooms, &[1, 7, 8, 10]),
        some_player(g, "Dee", rooms, &[0, 0, 7]),
        monster("wolf", "a wolf"),
        some_player(g, "Anton", rooms, &trusts),
        some_player(g, "Borin", rooms, &trusts),
        some_player(g, "god", rooms, &trusts),
        monster("ann dog", "a dog"),
    ];
    let linked = (4..=6).filter(|_| g.bool_with(0.7));
    let connected: Vec<_> = [0, 1, WOLF].into_iter().chain(linked).collect();
    takes_shape(&mut characters, OWN, WOLF, None);
    for body in [OWN, WOLF] {
        characters[body].hit_points = Some(g.int(1..=5_000));
    }
    let mut scene = scene(characters);
    let names = [
        "The stable",
        "The yard",
        "A room with a name of more than forty letters",
    ];
    scene.land.rooms = (names.into_iter().zip(0..rooms))
        .map(|(name, room)| Room {
            name: name.into(),
            zone: room as u16 / 2,
            ..Room::default()
        })
        .collect();
    scene.land.ask_monsters();
    scene.writing = connected
        .iter()
        .copied()
        .filter(|_| g.bool_with(0.1))
        .collect();
    scene.connections = connected.into_iter().map(Some).collect();

    let asks = (0..10).map(|_| {
        let command = *g.pick(&["who", "who", "who", "whozone"]);
        let mut words = String::from(*g.pick(&["", "", " "]));
        if g.bool_with(0.7) {
            words.push('-');
            let letters = b"cilthsrfbdazwmngo123456789$*?";
            let count = g.int(0..=4);
            words.extend((0..count).map(|_| char::from(*g.pick(&letters[..]))));
            words.push(' ');
        }
        words += g.pick(&[
            "", "", "", "an", "ANN", "wolf", "dee", "god", "gods", "wanted", "ann x",
        ]);
        does(*g.pick(&[0, 1, 1, 1, WOLF]), command, &words)
    });
    Case {
        asks: asks.collect(),
        scene,
    }
}

/// Everybody reads the same, whoever asks and whatever for.
#[test]
fn everybody_plays_whom_the_server_shows() {
    let mut server = Server::new(program());
    let outcomes = SEEN.map(|(outcome, _)| outcome);
    reaches(&outcomes, 2_000, some_case, |case| {
        server.lay_out(&case.scene);
        let mut ours = Ours::new(&case.scene);
        for ask in &case.asks {
            for event in shown(&mut server, &mut ours, ask) {
                let Event::Read(_, text) = event else {
                    continue;
                };
                let text = String::from_utf8_lossy(text.as_bytes()).into_owned();
                for (outcome, words) in SEEN {
                    cover(text.contains(words), outcome);
                }
            }
        }
    });
}
