//! Something that somebody throws or shoots comes to somebody in another room, in the server and in
//! `game::fight`: `range_hit`, and the round after it.

use conformance::blow::{Ours, Setting, Step, Thing, Where, theirs};
use ephyra::Source;
use game::class::Class;
use game::slot::Slot;
use game::world::code::ItemKind;
use game::world::flags::{DoorFlags, ItemFlags};
use game::world::number::Direction;
use rules::flags::Immunities;
use rules::position::Position;

use super::server;
use super::whole::{Mark, monster, once, played, setting};
use crate::{cover, reaches};

const TEXTS: [(&str, &str); 3] = [
    ("it misses", "narrowly misses you!"),
    ("it hits", "hits you!"),
    ("the one who has thrown it reads of the death", " is dead! "),
];

const CHARGES: &str = "a monster charges";
const KEPT_OFF: &str = "the only one with immunity to piercing misses";
const KEPT_OFF_THE_OTHER: &str = "it hits the only one with immunity to piercing";
const UNSEEN: &str = "a monster that could charge does not see them";
const BUSY: &str = "a monster fights somebody else";
const RISES: &str = "a monster in a fighting stance gets up to charge";
const SLEEPS: &str = "a monster sleeps on";
const RUNS: &str = "a monster runs there in the next round";

/// Each has more classes than a warrior and a thief.
const OTHERS: [Class; 4] = [Class::Mage, Class::Cleric, Class::Ranger, Class::Bard];

/// The first one throws it at the second one. The others are around either of them.
fn throws(g: &mut Source) -> (Setting, Vec<Step>, Vec<u32>) {
    let mut setting = setting(g);
    let way = *g.pick(&Direction::ALL);
    let door = *g.pick(&[
        DoorFlags(0),
        DoorFlags(0),
        DoorFlags::ISDOOR,
        DoorFlags::ISDOOR.with(DoorFlags::CLOSED),
    ]);
    setting.exits = vec![(way, Where::Near, door)];
    setting.lead_back = true;
    for (who, one) in setting.people.iter_mut().enumerate() {
        one.at = match who {
            0 => Where::Here,
            1 => Where::Near,
            _ => *g.pick(&[Where::Here, Where::Near, Where::Near]),
        };
        if once(g, 4) {
            let immune = &mut one.own.immunity.immune;
            *immune = immune.with(Immunities::PIERCE);
        }
        if one.played.is_some() && g.bool() {
            one.others = vec![(*g.pick(&OTHERS), g.int(1..=60))];
            one.thief = *g.pick(&[0, 20]);
        }
        one.habits.rushes_to = g.bool().then_some(Where::Here);
    }
    let one = &mut setting.people[0];
    one.hit_points = one.hit_points.max(1);
    if one.position != Position::Mounted {
        one.position = Position::Standing;
    }
    let mut steps = Vec::new();
    let other = setting.people.iter().skip(2);
    let mut other = other.zip(2..).filter(|(one, _)| one.at == Where::Near);
    if let Some((_, other)) = other.next()
        && g.bool()
    {
        steps.push(Step::Begins(1, other));
    }
    arrival(g, setting, way, steps)
}

/// On an open road a monster can see its attacker. Vary what keeps it from
/// answering, and who is immune, independently of the chance to hit.
fn on_a_road(g: &mut Source) -> (Setting, Vec<Step>, Vec<u32>) {
    let way = *g.pick(&Direction::ALL);
    let mut shooter = monster();
    let mut player = played(g);
    player.is_god = false;
    shooter.played = Some(player.clone());
    shooter.hit_bonus = 40;
    let mut other = monster();
    other.at = Where::Near;
    other.habits.rushes_to = Some(Where::Here);
    let mut witness = monster();
    witness.at = Where::Near;
    witness.played = Some(player);
    let mut door = DoorFlags(0);
    let mut steps = Vec::new();
    if g.bool() {
        other.own.immunity.immune = Immunities::PIERCE;
    } else {
        shooter.own.immunity.immune = Immunities::PIERCE;
    }
    match g.int(0..=5) {
        0 => door = DoorFlags::ISDOOR.with(DoorFlags::CLOSED),
        1 => other.position = Position::Sleeping,
        2 => steps.push(Step::Begins(1, 2)),
        3 => {
            shooter.own.immunity.immune = Immunities(0);
            other.own.immunity.immune = Immunities(0);
            other.hit_points = 1;
        }
        4 => {
            // A player can read the message when an arrow hits them.
            shooter.own.immunity.immune = Immunities(0);
            other.own.immunity.immune = Immunities::PIERCE;
            other.played = shooter.played.clone();
        }
        // Jaduka starts in this position without an opponent. Force the miss
        // here so that no damage could have changed the position first.
        _ if shooter.own.immunity.immune.has(Immunities::PIERCE) => {
            other.position = Position::Fighting;
        }
        _ => {}
    }
    let scene = Setting {
        flags: Default::default(),
        sector: game::world::code::Sector::Field,
        exits: vec![(way, Where::Near, door)],
        lead_back: true,
        is_free_for_all: false,
        is_chaos_night: false,
        people: vec![shooter, other, witness],
        things: Vec::new(),
    };
    arrival(g, scene, way, steps)
}

fn arrival(
    g: &mut Source,
    mut setting: Setting,
    way: Direction,
    mut steps: Vec<Step>,
) -> (Setting, Vec<Step>, Vec<u32>) {
    let thing = setting.things.len();
    setting.things.push(Thing {
        by: 0,
        on: Slot::Loaded,
        kind: ItemKind::Missile,
        values: [50, g.int(0..=9), 0, 0],
        weight: 1,
        flags: ItemFlags(0),
        is_kept: false,
        falls: false,
        rent: 0,
        effects: Vec::new(),
        comes_last: false,
    });

    steps.push(Step::Throws {
        by: 0,
        whom: 1,
        thing,
        way,
        rooms: g.int(1..=6),
    });
    // A god is told of whoever hunts them, and the driver knows of no hunt.
    let by = setting.people[0].played.as_ref();
    if by.is_none_or(|played| !played.is_god) {
        steps.push(Step::Round);
    }
    let choices = (0..80).map(|_| g.int(0..100_000)).collect();
    (setting, steps, choices)
}

#[test]
fn what_comes_from_afar_hits_and_angers_as_in_the_server() {
    let mut outcomes = TEXTS.map(|(outcome, _)| outcome).to_vec();
    outcomes.extend([
        CHARGES,
        KEPT_OFF,
        KEPT_OFF_THE_OTHER,
        UNSEEN,
        BUSY,
        RISES,
        SLEEPS,
        RUNS,
    ]);
    let mut server = server();
    let encounters = |g: &mut Source| [throws(g), on_a_road(g)];
    reaches(&outcomes, 600, encounters, |pair| {
        for (setting, steps, choices) in pair {
            let mut ours = Ours::new(&setting);
            ours.enter(&mut server, &choices);
            let mut is_charging = false;
            for step in steps {
                let theirs = theirs(&mut server, step, |_| None);
                let ours = ours.does(step);
                assert_eq!(ours, theirs, "{step:?}\nin {setting:#?}");
                let reads = |text| Mark::Text(text).is_in(&ours.events);
                if step == Step::Round {
                    cover(is_charging && Mark::Part("move").is_in(&ours.events), RUNS);
                }
                if !matches!(step, Step::Throws { .. }) {
                    continue;
                }
                for (outcome, text) in TEXTS {
                    cover(reads(text), outcome);
                }
                is_charging = ours.then.charging.contains(&1);
                cover(is_charging, CHARGES);
                let [by, whom] = [0, 1].map(|who| &setting.people[who]);
                let is_immune = |who: usize| {
                    let is = &setting.people[who].own.immunity;
                    is.immune.has(Immunities::PIERCE)
                };
                cover(
                    is_immune(0) && !is_immune(1) && reads("narrowly misses"),
                    KEPT_OFF,
                );
                cover(
                    !is_immune(0) && is_immune(1) && by.played.is_some() && reads("hits you!"),
                    KEPT_OFF_THE_OTHER,
                );
                let stays = |position: Position| {
                    let is = ours.then.people[1].as_ref();
                    let lies = is.is_some_and(|is| is.position == i64::from(position as i8));
                    whom.played.is_none() && lies && !is_charging
                };
                cover(stays(Position::Standing), UNSEEN);
                let target = ours.then.people[1].as_ref();
                cover(
                    stays(Position::Fighting) && target.is_some_and(|is| is.fights.is_some()),
                    BUSY,
                );
                cover(
                    whom.position == Position::Fighting
                        && is_charging
                        && target
                            .is_some_and(|is| is.position == i64::from(Position::Standing as i8))
                        && reads("quickly stands up."),
                    RISES,
                );
                cover(stays(Position::Sleeping), SLEEPS);
            }
        }
    });
}
