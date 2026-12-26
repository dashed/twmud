//! The same steps on a spell while it waits and while the game holds its timer.

use conformance::drive::{Program, numbers};
use conformance::land::{Character, Land, Ours, Room};
use conformance::movement::flag::ACT_ISNPC;
use conformance::steps;
use conformance::world::NOW;
use game::pulse::{Event, Heart};
use game::skills::Skill;
use game::world::code::Sector;
use game::world::live::{CharacterId, Performing, RoomId, Things, Timer, World};
use game::world::number::RoomNumber;
use game::world::template;
use rules::position::Position;
use serde_json::{Value, json};

pub(super) fn serve(which: &str) {
    match which {
        "cpp" | "keeps" | "forest" | "aura" => {
            let path = std::env::var_os("PULSE").expect("PULSE is not set");
            let mut program = Program::new(path.as_ref());
            let kind = match which {
                "cpp" => 0,
                "keeps" => 1,
                "forest" => 2,
                "aura" => 3,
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
        "rust" | "skips" | "grows" => {
            let mut cast = None;
            drive(|action| {
                if action == "reset" {
                    cast = Some(Cast::new(which == "grows"));
                }
                let cast = cast.as_mut().unwrap();
                cast.step(action, which == "skips");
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

struct Cast {
    world: World,
    who: CharacterId,
    here: RoomId,
    number: RoomNumber,
    removed: Option<template::Room>,
    heart: Heart<Timer>,
    in_hand: Option<Performing>,
    forest: bool,
}

impl Cast {
    fn new(forest: bool) -> Self {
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
            ours.world.waits_for_others(who, Skill::Enforest, 0);
        }
        Self {
            world: ours.world,
            who,
            here,
            number,
            removed: None,
            heart,
            in_hand: None,
            forest,
        }
    }

    fn step(&mut self, action: &str, skips: bool) {
        let (world, who, here) = (&mut self.world, self.who, self.here);
        match action {
            "reset" => {}
            "begin" => {
                self.heart.begin(NOW);
                while let Some(event) = self.heart.next(world) {
                    if let Event::Timer {
                        what: Timer::Rite(timer),
                        ..
                    } = event
                    {
                        self.in_hand = Some(timer);
                        break;
                    }
                }
            }
            "finish" => {
                let timer = self.in_hand.take().unwrap();
                if !skips || world.room(here).is_none() {
                    assert_eq!(world.rite_goes_on(timer), None);
                }
                while let Some(event) = self.heart.next(world) {
                    assert!(matches!(event, Event::Phase(_)));
                }
            }
            "expire" => {
                let _ = world.end_rites(who);
            }
            "lose_caster" => {
                let _ = world.extract_character(who, Things::Go).unwrap();
            }
            "lose_room" => {
                if world.character(who).is_some() {
                    assert_eq!(world.leave(who), Some(here));
                }
                let removed = world.remove_room(here).unwrap();
                assert_ne!(removed.sector, Sector::Forest.into());
                self.removed = Some(removed);
            }
            "rebuild" => {
                let new = world.enter_room(self.removed.take().unwrap()).unwrap();
                if world.character(who).is_some() {
                    let _ = world.enter(who, new).unwrap();
                }
            }
            _ => unreachable!(),
        }
    }

    fn state(&mut self) -> Value {
        let world = &mut self.world;
        self.heart.hears(world);
        let room = world.room(self.here).is_some();
        let new_room = world
            .find_room(self.number)
            .is_some_and(|id| id != self.here);
        let live = if self.forest {
            let forest = Sector::Forest.into();
            world
                .room(self.here)
                .is_some_and(|room| room.sector == forest)
        } else {
            world.takes_part(self.who, Skill::Enforest).is_some()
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
