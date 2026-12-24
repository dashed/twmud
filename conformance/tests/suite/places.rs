//! Who and what is where: the C++ server's own functions (`drive/places.c`).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::places::{
    CONTINUAL_DARK, CONTINUAL_LIGHT, FLAGS, Item, LIGHT, Place, SLOT_HEAD, SLOT_LIGHT, Seen,
    Server, Step, WORN,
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
