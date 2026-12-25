//! What people set for themselves, and gods for others or for all: whoever types it, everybody must
//! read the same as in the C++ server, and the same has to be set after it. Other commands of this
//! kind join these.

use conformance::land::Own;
use conformance::telling::{Agreements, Does};
use game::world::live::{Duels, Guild};

use super::looking::{both, does, shown};
use super::*;
use crate::shapes::takes_shape;

const PLR_PKILLER: i64 = 1 << 17;

/// Who asks: a god, two players, one more in the shape of a wolf, and a monster that a player has
/// borrowed.
const GOD: usize = 0;
const ANN: usize = 1;
const BEN: usize = 2;
const OWN: usize = 3;
const WOLF: usize = 4;
const LENDER: usize = 5;
const DOG: usize = 6;

const ASKS: [&str; 32] = [
    "on",
    "ON",
    "o",
    "on now",
    "off",
    "of ann",
    "off the Ben",
    "OFF 2.ben",
    "off wolf",
    "off dog",
    "off self",
    "off nobody",
    "stat",
    "s",
    "clan",
    "c",
    "arena",
    "Are",
    "none",
    "n",
    "noloot sword on",
    "noloot sword off",
    "noloot sword stat",
    "noloot sword st",
    "noloot long s",
    "no apple o",
    "noloot gem on",
    "noloot sword",
    "noloot sword on now",
    "help",
    "",
    "kill",
];

/// What somebody reads, and by which words it is known.
const SEEN: [(&str, &str); 17] = [
    ("no god agrees", "God's aren't"),
    ("nobody without a guild agrees", "must be in a clan"),
    ("agrees", "has now been set on"),
    ("nobody to ask", "pick a target"),
    ("nobody like that", "that person here"),
    ("taken back", "flag has been set off"),
    ("told whose", "'s pkill flag off"),
    ("has agreed", "ON"),
    ("has not agreed", "OFF"),
    ("wrong syntax", "Syntax for"),
    ("no such item", "No object exists"),
    ("nobody may loot", "has been nolooted"),
    ("all may loot", "may now be looted"),
    ("asked and spared", "can not be looted"),
    ("asked and not spared", "can be looted"),
    ("help for a member", "pkill on:"),
    ("help for a great god", "pkill arena:"),
];

const DONE: [&str; 7] = [
    "duels of guilds",
    "duels for everybody",
    "duels for nobody",
    "a god in a shape allows duels",
    "a shape agrees",
    "a shape loses it with the guild",
    "it is lost with the guild",
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    /// Those who ask, and one after whose question there may be a guild less.
    asks: Vec<Say>,
    closes: Option<(usize, Guild)>,
}

fn some_case(g: &mut Source) -> Case {
    let player = |g: &mut Source, name: &str, trusts: &[i64]| Character {
        words: name.to_lowercase().as_str().into(),
        trust: *g.pick(trusts),
        flags: some_of(g, &[PLR_COLOR], 0.8) | some_of(g, &[PLR_PKILLER], 0.1),
        affected: some_of(g, &[AFF_INVISIBLE], 0.1) | some_of(g, &[AFF_BLIND], 0.03),
        guild: *g.pick(&[0, 1, 1, 2, 25, 26, -1]),
        has_agreed: g.bool(),
        own: Some(Own {
            kills: [*g.pick(&[0, 3, i32::MAX, -1]), g.int(0..=20)],
            ..Own::default()
        }),
        ..somebody(name)
    };
    let monster = |name: &str| Character {
        words: name.into(),
        body: ACT_ISNPC,
        flags: PLR_COLOR,
        ..somebody(&format!("a {name}"))
    };
    let mortal = [0, 0, 0, 0, 1, 6];
    let mut characters = vec![
        player(g, "Gee", &[7, 8, 9]),
        player(g, "Ann", &mortal),
        player(g, "Ben", &mortal),
        player(g, "Cid", &[0, 0, 0, 7]),
        monster("wolf"),
        player(g, "Dee", &[0, 9]),
        monster("dog"),
    ];
    takes_shape(&mut characters, OWN, WOLF, None);
    characters[DOG].shape_of = Some(LENDER);
    let mut scene = scene(characters);
    scene.land.ask_monsters();
    scene.connections = [GOD, ANN, BEN, WOLF, DOG].map(Some).to_vec();
    scene.writing = scene.connections.iter().flatten().copied().collect();
    scene.writing.retain(|_| g.bool_with(0.1));
    let asks = (0..14).map(|_| {
        let who = *g.pick(&[GOD, GOD, ANN, BEN, WOLF, WOLF, DOG]);
        does(who, "pkill", g.pick(&ASKS))
    });
    let asks = asks.collect::<Vec<_>>();
    let guild = Guild::from_number(*g.pick(&[1, 1, 2, 25])).expect("a guild");
    let closes = g.bool_with(0.4).then(|| (g.int(0..asks.len()), guild));
    Case {
        scene,
        asks,
        closes,
    }
}

#[test]
fn what_is_set_is_the_same() {
    let mut server = Server::new(program());
    let outcomes: Vec<_> = SEEN.map(|(outcome, _)| outcome).into_iter().collect();
    let outcomes = [&outcomes[..], &DONE].concat();
    reaches(&outcomes, 2_000, some_case, |case| {
        let mut ours = both(&mut server, &case.scene, 1);
        let mut had = ours.agreements();
        assert_eq!(had, server.agreements());
        for (n, ask) in case.asks.iter().enumerate() {
            if let Some((_, guild)) = case.closes.filter(|(after, _)| *after == n) {
                server.close_guild(guild);
                ours.land.world.close_guild(guild);
            }
            let read = shown(&mut server, &mut ours, ask);
            for event in &read {
                let Event::Read(_, text) = event else {
                    continue;
                };
                let text = String::from_utf8_lossy(text.as_bytes());
                for (outcome, words) in SEEN {
                    cover(text.contains(words), outcome);
                }
            }
            let has = ours.agreements();
            assert_eq!(has, server.agreements(), "after {ask:?} in {case:#?}");
            note(ask, &had, &has);
            had = has;
        }
    });
}

fn note(ask: &Say, had: &Agreements, has: &Agreements) {
    let Say::Do(Does { who, .. }) = ask else {
        panic!("everybody types");
    };
    cover(
        has.duels == Duels::Guilds && had.duels != has.duels,
        DONE[0],
    );
    cover(has.duels == Duels::Everybody, DONE[1]);
    cover(has.duels == Duels::Off, DONE[2]);
    cover(*who == WOLF && had.duels != has.duels, DONE[3]);
    let changes = |own: usize, to: bool| had.agreed[own] != to && has.agreed[own] == to;
    cover(*who == WOLF && changes(OWN, true), DONE[4]);
    cover(*who == WOLF && changes(OWN, false), DONE[5]);
    cover(
        [ANN, BEN]
            .iter()
            .any(|own| who == own && changes(*own, false)),
        DONE[6],
    );
}
