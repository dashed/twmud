//! The strength of a monster who puts on a weapon: `raw_equip` with `GiveMinStrToWield` in the
//! server itself (`drive/effects.c`), and `World::put`.

use conformance::arrivals::login;
use conformance::effects::Server;
use conformance::effects::rust::{somebody, world};
use conformance::places::{Lowest, MONSTER, blank};
use conformance::world::NOW;
use ephyra::{Source, gens};
use game::effects::Effects;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::slot::Slot;
use game::world::code::ItemKind;
use game::world::live::player::Player;
use game::world::live::{Causes, CharacterId, Newcomer, OwnFlags, Place, World};
use game::world::number::ItemNumber;
use game::world::template;

use super::steps::program;
use crate::{cover, reaches};

/// `APPLY_STR` in structs.h.
const STRENGTH: i8 = 1;

/// A monster has its strength from its kind, and the two others have this one.
#[derive(Clone, Copy, Debug)]
enum Who {
    Monster,
    Shape(Strength),
    Player(Strength),
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// A spell that makes them so much stronger.
    Begins(i64),
    /// The spell with this number is over, which goes round.
    Ends(usize),
    /// Something goes to this place, or what is there is taken off.
    Wears {
        place: usize,
        kind: ItemKind,
        weight: i32,
        by: i64,
    },
}

fn enters(world: &mut World, who: Who) -> CharacterId {
    let mut monster = || world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    let (strength, is_shape) = match who {
        Who::Monster => return monster(),
        Who::Shape(strength) => (strength, true),
        Who::Player(strength) => (strength, false),
    };
    let own = Numbers {
        strength,
        ..Numbers::default()
    };
    let new = Newcomer {
        causes: Causes::new(own, OwnFlags::OfRace, Effects::default()),
        ..somebody(world)
    };
    let player = world.enter_player(login("Zorbane"), new, Player::default());
    if !is_shape {
        return player;
    }
    let shape = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    let _ = world.take_shape(player, shape, NOW).unwrap();
    shape
}

fn strength(world: &World, who: CharacterId) -> Strength {
    world.numbers_of(who).unwrap().strength
}

/// Does it in the world, and says it as the driver reads it. None if there is nothing to do.
fn does(world: &mut World, who: CharacterId, step: Step) -> Option<String> {
    let (on, flags) = (STRENGTH, 0);
    Some(match step {
        Step::Begins(by) => {
            world.effects_mut(who).unwrap().begin(Effect {
                of: 1,
                left: 5,
                change: Change { on, by, flags },
                lasts: Lasts::Hours,
                bonus: 0,
                caster: None,
            });
            format!("effect 1 5 {by} {on} 0 0 0 0 0")
        }
        Step::Ends(which) => {
            let all = world.character(who).unwrap().causes().effects().list();
            let which = which.checked_rem(all.len())?;
            let id = all[which].0;
            world.effects_mut(who).unwrap().end(id);
            format!("end {which}")
        }
        Step::Wears {
            place,
            kind,
            weight,
            by,
        } => {
            let slot = Slot::ALL[place];
            if let Some(worn) = world.worn(who, slot) {
                world.put(worn, Place::Carried(who)).unwrap();
                return Some(format!("take {place}"));
            }
            let mut item = blank(ItemNumber(0));
            item.kind = kind.into();
            item.weight = weight.into();
            item.effects[0] = template::Effect { on: on.into(), by };
            world.add_item(item, Place::Worn(who, slot)).unwrap();
            format!("wear {place} {} 0 {weight} {on} {by}", kind as i8)
        }
    })
}

fn who(g: &mut Source) -> Who {
    let own = Strength {
        points: g.int(3..=25),
        percent: *g.pick(&[0, 0, 0, 50, 100]),
    };
    match g.int(0..10) {
        0 | 1 => Who::Shape(own),
        2 | 3 => Who::Player(own),
        _ => Who::Monster,
    }
}

fn step(g: &mut Source) -> Step {
    match g.int(0..10) {
        // The strongest of them lead to where a strength ends.
        0 => Step::Begins(g.int(-128..=127)),
        1 => Step::Begins(g.int(-6..=12)),
        2..4 => Step::Ends(g.index(4)),
        _ => Step::Wears {
            place: g.int(15..=17),
            kind: *g.pick(&[ItemKind::Weapon, ItemKind::Weapon, ItemKind::Worn]),
            weight: match g.int(0..4) {
                0 => g.int(-1..=60),
                _ => g.int(14..=27),
            },
            by: *g.pick(&[0, 0, -1, 1, 2, 2, 3, 5]),
        },
    }
}

const OUTCOMES: [&str; 8] = [
    "a weapon makes a monster stronger",
    "a weapon makes a monster weaker",
    "the way back leads elsewhere",
    "a spell is over that began before the weapon",
    "they stay as strong without the weapon",
    "a second weapon",
    "a shape",
    "a player",
];

/// Whatever comes and goes, before the weapon and after it.
#[test]
fn a_weapon_makes_a_monster_as_strong_as_there() {
    let mut server = Server::new(program());
    let steps = gens::vec(step).len(3..=16);
    reaches(
        &OUTCOMES,
        1000,
        (who, steps),
        |(is, steps): (Who, Vec<Step>)| {
            let mut world = world();
            let who = enters(&mut world, is);
            server.ask(match is {
                Who::Player(_) => "player 0",
                _ => "monster 0 0 0 0 0",
            });
            if let Who::Shape(_) = is {
                server.ask("set shape 1");
            }
            let Strength { points, percent } = strength(&world, who);
            server.ask(&format!("set strength {points}"));
            server.ask(&format!("set more {percent}"));

            let is_weapon = |world: &World, place: usize| {
                let item = world.worn(who, Slot::ALL[place]);
                let item = item.and_then(|item| world.item(item));
                item.is_some_and(|item| item.kind.known() == Some(ItemKind::Weapon))
            };
            let armed = |world: &World| (15..=17).filter(|at| is_weapon(world, *at)).count();
            let mut before_the_weapon = 0;
            for step in steps {
                let (before, had) = (strength(&world, who), armed(&world));
                let spells = world.character(who).unwrap().causes().effects().list();
                let oldest = spells.len();
                let own = world.character(who).unwrap().causes().own().strength;
                let Some(request) = does(&mut world, who, step) else {
                    continue;
                };
                let theirs = server.ask(&request);
                let now = strength(&world, who);
                let seen: [i64; 2] = [now.points.into(), now.percent.into()];
                assert_eq!(seen[..], theirs.numbers[..2], "{is:?}: {request}");

                let has = armed(&world);
                let takes_one_up = has > had;
                match is {
                    Who::Shape(_) => cover(takes_one_up, "a shape"),
                    Who::Player(_) => cover(takes_one_up, "a player"),
                    Who::Monster => {
                        let causes = world.character(who).unwrap().causes();
                        let changes = causes.effects().changes(&world.worn_changes(who));
                        let changes = changes.iter().filter(|change| change.on == STRENGTH);
                        let steps: i64 = changes.map(|change| change.by).sum();
                        // What the weapon needs, with the percent that they had.
                        let wanted = Strength {
                            points: now.points,
                            ..own.by(steps)
                        };
                        let elsewhere = wanted.by(-steps).by(steps).points != now.points;
                        cover(takes_one_up && now.points > before.points, OUTCOMES[0]);
                        cover(takes_one_up && now.points < before.points, OUTCOMES[1]);
                        cover(takes_one_up && elsewhere, OUTCOMES[2]);
                        if takes_one_up {
                            before_the_weapon = oldest;
                        }
                        if let Step::Ends(which) = step
                            && which % oldest >= oldest - before_the_weapon.min(oldest)
                        {
                            cover(has > 0, OUTCOMES[3]);
                            before_the_weapon = before_the_weapon.saturating_sub(1);
                        }
                        cover(has < had && now == before, OUTCOMES[4]);
                        cover(takes_one_up && had > 0, OUTCOMES[5]);
                    }
                }
            }
        },
    );
}

/// A dwarven guard with their two-handed axe, which weighs 20 and makes them stronger by 2, and
/// Grognitz with the Crystal Blade. No spell that comes and goes takes the weapon from them.
#[test]
fn whoever_is_armed_stays_strong_enough() {
    let mut server = Server::new(program());
    for (weight, by, strong) in [(20, 2, 20), (24, 2, 24), (20, 0, 20), (7, 1, 16)] {
        server.ask("monster 0 0 0 0 0");
        let mut points = |request: &str| server.ask(request).numbers[0];
        assert_eq!(points(&format!("wear 16 5 0 {weight} 1 {by}")), strong);
        assert_eq!(
            points("effect 59 5 3 1 0 0 0 0 0"),
            strong + 3 - i64::from(strong == 16)
        );
        assert_eq!(points("end 0"), strong, "{weight} {by}");
    }
}

/// All steps that things and spells can make together, and more, lead back to the points that they
/// started with. The items of the game can make at most 50 steps down, if somebody wears the worst of
/// them everywhere. Of those who are more than 100 steps down some would have to have more than 127
/// points of their own, which nobody has.
#[test]
fn some_strength_leads_to_each() {
    let (mut elsewhere, mut at_the_end) = (0, 0);
    for points in 16..=26 {
        for percent in 0..=100 {
            let wanted = Strength { points, percent };
            for steps in -130..=130 {
                let own = wanted.before(steps);
                if steps < -100 && own.points == 127 {
                    assert!(own.by(steps).points <= points, "{wanted:?} {steps}");
                    at_the_end += 1;
                    continue;
                }
                assert_eq!(own.by(steps).points, points, "{wanted:?} {steps}");
                elsewhere += u32::from(own != wanted.by(-steps));
            }
        }
    }
    assert!(elsewhere > 0 && at_the_end > 0);
}
