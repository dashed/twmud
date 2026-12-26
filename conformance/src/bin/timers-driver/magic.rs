//! The same steps on a spell while it waits and while the game holds its timer.

use conformance::drive::{Program, numbers};
use conformance::land::{Character, Land, Ours, Room};
use conformance::movement::flag::ACT_ISNPC;
use conformance::spells::{FireAura, Place, Probe};
use conformance::steps;
use conformance::world::NOW;
use game::pulse::{Event, Heart};
use game::skills::{Aura, Skill};
use game::world::code::Sector;
use game::world::live::{Beat, CharacterId, Performing, RoomId, Things, Timer, World};
use game::world::number::RoomNumber;
use game::world::template;
use rules::position::Position;
use serde_json::{Value, json};

pub(super) fn serve(which: &str) {
    match which {
        "cpp" | "keeps" | "forest" | "aura" | "group" => {
            let path = std::env::var_os("PULSE").expect("PULSE is not set");
            let mut program = Program::new(path.as_ref());
            let kind = match which {
                "cpp" => 0,
                "keeps" => 1,
                "forest" => 2,
                "aura" => 3,
                "group" => 4,
                _ => unreachable!(),
            };
            drive(|action| {
                let read = program.ask(&format!("s_{action} {kind}"));
                let &[
                    room,
                    new_room,
                    caster,
                    linked,
                    waiting,
                    running,
                    ended,
                    frees,
                ] = &numbers(&read)[..]
                else {
                    panic!("{action}: {read}");
                };
                json!({
                    "room": room != 0, "new_room": new_room != 0, "caster": caster != 0,
                    "linked": linked != 0, "waiting": waiting != 0, "running": running != 0,
                    "ended": ended != 0, "frees": frees,
                })
            });
        }
        "rust" | "skips" | "grows" | "burns" | "loses" | "stops" | "probe" | "target" | "alone"
        | "ambush" | "early" => {
            let mut cast = None;
            drive(|action| {
                if action == "reset" {
                    cast = Some(match which {
                        "burns" | "loses" | "stops" => Cast::player(false),
                        "probe" | "target" | "alone" => Cast::player(true),
                        _ => Cast::new(which),
                    });
                }
                let cast = cast.as_mut().unwrap();
                cast.step(action, which);
                cast.state()
            });
        }
        _ => panic!("no such magic: {which}"),
    }
}

fn drive(mut step: impl FnMut(&str) -> Value) {
    let mut seen = Value::Null;
    steps::serve(|request| {
        let action = request.map_or("reset", |(name, _)| name);
        let enabled = match action {
            "reset" => true,
            "begin" => seen["waiting"] == true,
            "finish" => seen["running"] == true,
            "expire" => seen["ended"] == false,
            "lose_caster" => seen["caster"] == true,
            "lose_room" => seen["room"] == true,
            "rebuild" => seen["room"] == false && seen["new_room"] == false,
            _ => panic!("no such step: {action}"),
        };
        if enabled {
            // The C++ callback is still on the stack if a walk stops mid-turn.
            if action == "reset" && seen["running"] == true {
                step("finish");
            }
            seen = step(action);
        }
        (enabled, seen.clone())
    });
}

enum Spell {
    Preparing(World, Skill),
    Forest(World),
    Fire(Box<FireAura>),
    Probe(Box<Probe>),
}

impl Spell {
    fn world(&mut self) -> &mut World {
        match self {
            Self::Preparing(world, _) | Self::Forest(world) => world,
            Self::Fire(fire) => fire.world(),
            Self::Probe(probe) => probe.world(),
        }
    }
}

enum Held {
    Timer(Performing),
    Aura(Beat),
}

struct Cast {
    spell: Spell,
    who: CharacterId,
    here: RoomId,
    number: RoomNumber,
    removed: Option<template::Room>,
    heart: Heart<Timer>,
    in_hand: Option<Held>,
}

impl Cast {
    fn new(which: &str) -> Self {
        let forest = which == "grows";
        let skill = match which {
            "ambush" | "early" => Skill::GroupAttack,
            _ => Skill::Enforest,
        };
        let land = Land {
            rooms: vec![Room::default()],
            characters: vec![Character {
                name: "Jan".into(),
                words: "jan".into(),
                room: Some(0),
                body: ACT_ISNPC,
                position: Position::Standing as i64,
                ..Character::default()
            }],
            ..Land::default()
        };
        let mut ours = Ours::new(&land);
        let (who, here) = (ours.characters[0], ours.rooms[0]);
        let number = ours.world.room(here).unwrap().number();
        let mut heart = Heart::start(NOW);
        if forest {
            // Make one forest, then end the druid's own part. The room has its own timer,
            // with more pulses left than any walk here.
            for left in [100, -1] {
                ours.world.spreads_forests(who, left);
                heart.begin(NOW);
                while let Some(event) = heart.next(&mut ours.world) {
                    if let Event::Timer {
                        what: Timer::Rite(timer),
                        ..
                    } = event
                    {
                        let _ = ours.world.rite_goes_on(timer);
                    }
                }
            }
            assert_eq!(ours.world.takes_part(who, Skill::Enforest), None);
        } else {
            ours.world.waits_for_others(who, skill, 0);
        }
        Self {
            spell: if forest {
                Spell::Forest(ours.world)
            } else {
                Spell::Preparing(ours.world, skill)
            },
            who,
            here,
            number,
            removed: None,
            heart,
            in_hand: None,
        }
    }

    fn player(probing: bool) -> Self {
        let mut heart = Heart::start(NOW);
        let (who, mut spell) = if probing {
            let probe = Probe::waiting();
            (probe.who(), Spell::Probe(Box::new(probe)))
        } else {
            let fire = FireAura::lit(&mut heart);
            (fire.who(), Spell::Fire(Box::new(fire)))
        };
        let here = spell.world().room_of(who).unwrap();
        Self {
            spell,
            who,
            here,
            number: Place::Here.room(),
            removed: None,
            heart,
            in_hand: None,
        }
    }

    fn step(&mut self, action: &str, which: &str) {
        let (who, here) = (self.who, self.here);
        let player = matches!(self.spell, Spell::Fire(_) | Spell::Probe(_));
        match action {
            "reset" => {}
            "begin" => {
                if let Spell::Fire(fire) = &mut self.spell {
                    self.in_hand = Some(Held::Aura(fire.begin(&mut self.heart)));
                    return;
                }
                let ambush = matches!(self.spell, Spell::Preparing(_, Skill::GroupAttack));
                let world = self.spell.world();
                let mut now = self.heart.now();
                if ambush {
                    self.heart.begin(now);
                    while let Some(event) = self.heart.next(world) {
                        assert!(matches!(event, Event::Phase(_)));
                    }
                    // In the control the pulse arrives without a new second.
                    if which != "early" {
                        now.0 += 1;
                    }
                }
                self.heart.begin(now);
                while let Some(event) = self.heart.next(world) {
                    if let Event::Timer {
                        what: Timer::Rite(timer),
                        ..
                    } = event
                    {
                        self.in_hand = Some(Held::Timer(timer));
                        break;
                    }
                }
            }
            "finish" => {
                match self.in_hand.take().unwrap() {
                    Held::Timer(timer) => {
                        let world = self.spell.world();
                        if which != "skips" || world.room(here).is_none() {
                            assert_eq!(world.rite_goes_on(timer), None);
                        }
                    }
                    Held::Aura(beat) => {
                        let Spell::Fire(fire) = &mut self.spell else {
                            unreachable!()
                        };
                        if which != "stops" || !fire.world().has_aura(who, Aura::Fire) {
                            fire.finish(beat);
                        }
                    }
                }
                while let Some(event) = self.heart.next(self.spell.world()) {
                    assert!(matches!(event, Event::Phase(_)));
                }
            }
            "expire" => match &mut self.spell {
                Spell::Probe(probe) if which == "target" => probe.lose_target(),
                Spell::Probe(probe) => {
                    let alone = which == "alone"
                        && self.in_hand.is_none()
                        && probe.world().room(here).is_some();
                    probe.retry(alone);
                }
                Spell::Fire(fire) => fire.world().drops_aura(who, Aura::Fire),
                Spell::Preparing(world, _) | Spell::Forest(world) => {
                    let _ = world.end_rites(who);
                }
            },
            "lose_caster" => {
                let world = self.spell.world();
                if player {
                    // This fixture player has never had a file.
                    let _ = world.extract_unsaved(who, Things::Go).unwrap();
                } else {
                    let _ = world.extract_character(who, Things::Go).unwrap();
                }
            }
            "lose_room" => {
                let world = self.spell.world();
                if player {
                    // A second psi may have joined even if the first has since left.
                    let near = world.find_room(Place::Near.room()).unwrap();
                    for guest in world.people(here).collect::<Vec<_>>() {
                        let _ = world.enter(guest, near).unwrap();
                    }
                } else if world.character(who).is_some() {
                    assert_eq!(world.leave(who), Some(here));
                }
                let removed = world.remove_room(here).unwrap();
                assert_ne!(removed.sector, Sector::Forest.into());
                self.removed = Some(removed);
                if which == "loses" && self.in_hand.is_some() {
                    world.drops_aura(who, Aura::Fire);
                }
            }
            "rebuild" => {
                let world = self.spell.world();
                let new = world.enter_room(self.removed.take().unwrap()).unwrap();
                assert_ne!(new, here);
                if world.character(who).is_some() {
                    let _ = world.enter(who, new).unwrap();
                }
            }
            _ => unreachable!(),
        }
    }

    fn state(&mut self) -> Value {
        let forest = matches!(self.spell, Spell::Forest(_));
        let probing = matches!(self.spell, Spell::Probe(_));
        let burns = matches!(self.spell, Spell::Fire(_));
        let preparing = match self.spell {
            Spell::Preparing(_, skill) => Some(skill),
            _ => None,
        };
        let world = self.spell.world();
        self.heart.hears(world);
        let room = world.room(self.here).is_some();
        let new_room = world
            .find_room(self.number)
            .is_some_and(|id| id != self.here);
        let live = if probing {
            world.probes(self.who).is_some()
        } else if burns {
            world.has_aura(self.who, Aura::Fire)
        } else if forest {
            let forest = Sector::Forest.into();
            world
                .room(self.here)
                .is_some_and(|room| room.sector == forest)
        } else {
            world.takes_part(self.who, preparing.unwrap()).is_some()
        };
        assert_eq!(world.check(), Vec::<String>::new());
        let timers = self.heart.timers().waiting();
        let waiting = timers.filter(|(_, t)| matches!(t, Timer::Rite(_)) && t.is_there(world));
        let waiting = waiting.count();
        assert!(waiting <= 1);
        // Here a release means no live rite and no callback holding its timer.
        // Old handles in the queue cannot fire. The C++ side counts actual frees.
        json!({
            "room": room, "new_room": new_room, "caster": world.character(self.who).is_some(),
            "linked": room && live, "waiting": waiting == 1, "running": self.in_hand.is_some(),
            "ended": !live, "frees": usize::from(!live && self.in_hand.is_none()),
        })
    }
}
