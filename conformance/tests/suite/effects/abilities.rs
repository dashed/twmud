//! The abilities as they count, against `GET_STR` and its sisters in the server itself
//! (`drive/effects.c`).

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use conformance::effects::rust::{somebody, world};
use conformance::effects::{Server, counted, read_counted};
use conformance::places::{Lowest, MONSTER};
use conformance::session::login;
use conformance::world::NOW;
use ephyra::Source;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::world::live::Things;
use game::world::live::player::Player;
use rules::abilities::{CutAbilities, Limit};

use super::steps::program;
use crate::{cover, reaches};

/// A mortal, a god and a monster, as the driver has them. Only the race of a mortal counts.
const KINDS: [i64; 3] = [0, 1, 2];

/// Strength, what is added to it, dexterity, constitution, intelligence, wisdom and charisma.
type Own = [i64; 7];

const MOST: Own = [127, 32767, 127, 127, 127, 127, 127];
const LEAST: Own = [-128, -32768, -128, -128, -128, -128, -128];

fn theirs(server: &mut Server, kind: i64, race: i64, own: Own) -> [u8; 8] {
    let own: Vec<String> = own.iter().map(i64::to_string).collect();
    let lines = server.lines(&format!("abilities {kind} {race} {}", own.join(" ")));
    read_counted(lines[0].strip_prefix("counts ").unwrap())
}

fn ours(kind: i64, race: i64, own: Own) -> [u8; 8] {
    let limit = match kind {
        0 => Limit::Mortal { race: race as i16 },
        _ => Limit::GodOrMonster,
    };
    let [
        points,
        percent,
        dexterity,
        constitution,
        intelligence,
        wisdom,
        charisma,
    ] = own;
    let numbers = Numbers {
        strength: Strength {
            points: points as i8,
            percent: percent as i16,
        },
        dexterity: dexterity as i8,
        constitution: constitution as i8,
        intelligence: intelligence as i8,
        wisdom: wisdom as i8,
        charisma: charisma as i8,
        ..Numbers::default()
    };
    counted(&CutAbilities::of(&numbers, limit))
}

/// The most and the least of each race, of those that nobody can choose too.
#[test]
fn each_race_has_its_most() {
    let mut server = Server::new(program());
    let mut different = BTreeSet::new();
    for race in -1..=127 {
        for kind in KINDS {
            let [most, least] = [MOST, LEAST].map(|own| {
                let theirs = theirs(&mut server, kind, race, own);
                assert_eq!(ours(kind, race, own), theirs, "{kind} {race}");
                theirs
            });
            assert_eq!(least, [1, 0, 1, 1, 1, 1, 1, 1]);
            different.insert(most);
        }
    }
    // 26 races, of which 21 differ, and once 25 everywhere.
    assert_eq!(different.len(), 22);
}

/// `World` knows who is a god and who a monster, and of which race a mortal is.
#[test]
fn the_world_cuts_by_who_it_is() {
    let mut world = world();
    for race in -1..=127 {
        for kind in KINDS {
            let mut new = somebody(&mut world);
            new.traits.race = race;
            let mut player = Player::default();
            player.rank.trust = i8::from(kind != 0);
            let who = match kind {
                2 => world
                    .new_monster(MONSTER, NOW, &mut Lowest)
                    .expect("a kind"),
                _ => world.enter_player(login("Zorbane"), new, player),
            };
            for on in 1..=6 {
                world.effects_mut(who).unwrap().begin(Effect {
                    of: 1,
                    left: 1,
                    change: Change {
                        on,
                        by: 100,
                        flags: 0,
                    },
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
            let limit = match kind {
                0 => Limit::Mortal { race },
                _ => Limit::GodOrMonster,
            };
            let cut = CutAbilities::of(&world.numbers_of(who).unwrap(), limit);
            assert_eq!(world.abilities_of(who), Some(cut), "{kind} {race}");
            assert_eq!(cut.wisdom() == 25, kind != 0, "{kind} {race}");
            let _ = world.extract_character(who, Things::Go).unwrap();
        }
    }
}

/// Often near what counts, and sometimes anything that the number can be.
fn near(g: &mut Source, near: RangeInclusive<i64>, any: RangeInclusive<i64>) -> i64 {
    if g.bool_with(0.7) {
        g.int(near)
    } else {
        g.int(any)
    }
}

/// Whatever the numbers are, and also for a race that nobody has heard of.
#[test]
fn they_count_as_there() {
    let mut server = Server::new(program());
    let somebody = |g: &mut Source| {
        let race = near(g, -1..=60, -32768..=32767);
        let mut own: Own = std::array::from_fn(|_| near(g, 10..=26, -128..=127));
        if g.bool_with(0.4) {
            own[0] = 18;
        }
        own[1] = near(g, -10..=110, -32768..=32767);
        (*g.pick(&KINDS), race, own)
    };
    reaches(
        &["cut", "18 and something", "a god or a monster"],
        1000,
        somebody,
        |(kind, race, own): (i64, i64, Own)| {
            let seen = ours(kind, race, own);
            assert_eq!(seen, theirs(&mut server, kind, race, own));
            cover(i64::from(seen[2]) < own[2], "cut");
            cover(seen[7] > 25, "18 and something");
            cover(kind != 0, "a god or a monster");
        },
    );
}
