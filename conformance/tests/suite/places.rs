//! Who and what is where: the C++ server's own functions (`drive/places.c`).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::places::{
    ARMOR_CLASS, CONTAINER, CONTINUAL_DARK, CONTINUAL_LIGHT, FLAGS, HITNDAM, Item, LIGHT, Place,
    SLOT_HEAD, SLOT_LIGHT, SLOT_WIELD, Seen, Server, Step, WEAPON, WORN,
};

fn program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("places", Build::Normal))
}

/// A room that is always dark, and one that never is.
const ROOMS: [(bool, bool); 2] = [(true, true), (false, false)];
const DARK_ROOM: usize = 0;
const OTHER_ROOM: usize = 1;

/// What there is after each of these steps.
fn after(steps: &[Step]) -> Vec<Seen> {
    let mut server = Server::new(program());
    server.begin(&ROOMS);
    steps.iter().map(|step| server.step(step)).collect()
}

fn somebody(room: usize) -> Step {
    Step::Character {
        monster: true,
        room: Some(room),
    }
}

fn torch(burns: i64) -> Step {
    Step::Item(Item {
        weight: 1,
        kind: LIGHT,
        burns,
        effects: vec![],
    })
}

fn worn(weight: i64, kind: i64, effects: &[(i64, i64)]) -> Step {
    Step::Item(Item {
        weight,
        kind,
        burns: 0,
        effects: effects.to_vec(),
    })
}

// ---- What patches 0104 to 0106 mended ------------------------------------------------------

/// Whether the dark room is lit after each step.
fn lit(steps: &[Step]) -> Vec<bool> {
    let all = after(steps);
    all.iter().map(|seen| !seen.rooms[DARK_ROOM].dark).collect()
}

/// As a zone gives a torch to a monster that is there already.
#[test]
fn a_torch_gives_light_where_it_is_lit() {
    let lit = lit(&[
        somebody(DARK_ROOM),
        torch(50),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        // One that has burned out gives none.
        somebody(DARK_ROOM),
        torch(0),
        Step::Put(1, Place::Worn(1, SLOT_LIGHT)),
        Step::Go(0, Some(OTHER_ROOM)),
    ]);
    assert_eq!(lit, [false, false, true, true, true, true, false]);
}

#[test]
fn whoever_leaves_takes_only_their_own_light() {
    let helmet = worn(1, WORN, &[(FLAGS, CONTINUAL_LIGHT)]);
    let lit = lit(&[
        torch(50),
        somebody(OTHER_ROOM),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        Step::Go(0, Some(DARK_ROOM)),
        somebody(DARK_ROOM),
        helmet,
        Step::Put(1, Place::Worn(1, SLOT_HEAD)),
        Step::Go(1, Some(OTHER_ROOM)),
        Step::Go(0, Some(OTHER_ROOM)),
    ]);
    assert_eq!(lit[3..], [true, true, true, true, true, false]);
}

/// Continual darkness takes in what was there before it, and gives it back when it leaves.
#[test]
fn darkness_takes_in_the_light_that_was_there_before() {
    let lit = lit(&[
        torch(50),
        torch(50),
        somebody(DARK_ROOM),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        somebody(OTHER_ROOM),
        Step::Flags(1, CONTINUAL_DARK),
        Step::Go(1, Some(DARK_ROOM)),
        somebody(OTHER_ROOM),
        Step::Put(1, Place::Worn(2, SLOT_LIGHT)),
        Step::Go(2, Some(DARK_ROOM)),
        Step::Go(2, Some(OTHER_ROOM)),
        Step::Go(1, Some(OTHER_ROOM)),
    ]);
    assert_eq!(
        lit[3..],
        [true, true, true, false, false, false, true, false, true]
    );
}

#[test]
fn an_item_that_ends_leaves_no_weight_behind() {
    let bag = |weight| worn(weight, CONTAINER, &[]);
    let all = after(&[
        somebody(OTHER_ROOM),
        bag(3),
        bag(2),
        worn(200, WORN, &[]),
        Step::Put(0, Place::Carried(0)),
        Step::Put(1, Place::Inside(0)),
        Step::Put(2, Place::Inside(1)),
        Step::Used(2),
        Step::Used(1),
        Step::Used(0),
    ]);
    let weights: Vec<_> = all[4..]
        .iter()
        .map(|seen| {
            let outer = seen.items.get(&0).map(|bag| bag.weight);
            (seen.characters[&0].weight, seen.characters[&0].count, outer)
        })
        .collect();
    let bag = |weight| (weight, 1, Some(weight));
    assert_eq!(
        weights,
        [bag(3), bag(5), bag(205), bag(5), bag(3), (0, 0, None)]
    );
}

#[test]
fn an_item_that_ends_while_worn_gives_nothing_more() {
    let armor = [(ARMOR_CLASS, -20), (FLAGS, CONTINUAL_LIGHT)];
    let all = after(&[
        somebody(OTHER_ROOM),
        worn(5, WORN, &armor),
        Step::Put(0, Place::Worn(0, SLOT_HEAD)),
        Step::Used(0),
    ]);
    let given: Vec<_> = all
        .iter()
        .map(|seen| (seen.characters[&0].armor, seen.characters[&0].flags))
        .collect();
    assert_eq!(given[1..], [(200, 0), (180, CONTINUAL_LIGHT), (200, 0)]);
}

/// The first is the whip of snorklewacker hide, without the movement points.
#[test]
fn an_item_that_loses_its_darkness_keeps_the_rest() {
    let armor = (ARMOR_CLASS, -20);
    let strength = (HITNDAM, 4);
    let dark = (FLAGS, CONTINUAL_DARK);
    let cases = [
        (vec![dark, strength], vec![strength]),
        (vec![strength, dark, armor], vec![strength, armor]),
        (vec![dark, dark, armor], vec![armor]),
        (
            vec![armor, strength, armor, strength, dark],
            vec![armor, strength, armor, strength],
        ),
        // Something else is in the same effect.
        (
            vec![(FLAGS, CONTINUAL_DARK | 1), armor],
            vec![(FLAGS, 1), armor],
        ),
    ];
    for (before, rest) in cases {
        let all = after(&[
            somebody(DARK_ROOM),
            worn(5, WEAPON, &before),
            Step::Put(0, Place::Worn(0, SLOT_WIELD)),
            somebody(OTHER_ROOM),
            worn(1, WORN, &[(FLAGS, CONTINUAL_LIGHT)]),
            Step::Put(1, Place::Worn(1, SLOT_HEAD)),
            Step::Go(1, Some(DARK_ROOM)),
            Step::Put(0, Place::Carried(0)),
        ]);
        let last = all.last().unwrap();
        assert_eq!(last.items[&0].effects, rest, "of {before:?}");
        assert_eq!(last.items[&1].effects, [], "the light");
        let bare = &last.characters[&0];
        assert_eq!((bare.armor, bare.hitroll), (200, 0), "of {before:?}");
    }
}
