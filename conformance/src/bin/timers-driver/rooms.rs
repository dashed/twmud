//! The same walks in the two games. The actors start on the bank, one
//! enters the water or the teleport, and a look may bring them back.

use conformance::drive::{Program, numbers};
use conformance::land::{Character, Exit, Land, Ours, Room};
use conformance::movement::flag::ACT_ISNPC;
use conformance::places::Lowest;
use conformance::steps;
use conformance::world::NOW;
use game::channels::log::LogLine;
use game::commands::Group;
use game::effects::change::Flags;
use game::gods::building::{self, Reading, Source};
use game::movement::{Arrives, carries_on, come_into};
use game::pulse::{Event, Heart, PULSES_IN_AN_HOUR};
use game::random::{Chances, Random};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::Sector;
use game::world::flags::{AffectFlags, TeleportFlags};
use game::world::live::{CharacterId, RoomId, Timer, Unbound, World};
use game::world::number::{Direction, RoomNumber, ZoneNumber};
use game::world::template::{River, Teleport};
use game::zones::Sweeps;
use rules::position::Position;
use serde_json::{Value, json};

#[path = "bells.rs"]
mod bells;

/// Both readers get this exact record. The destination and speed stay
/// the same so the only change to a later tick comes from cancellation.
fn record(river: bool) -> Vec<u8> {
    let numbers = if river {
        "7 1 0\nD0\n~\n~\n3 -1 2"
    } else {
        "-1 1 2 1 0"
    };
    format!("#1\nChanged~\nReeds.~\n0 0 {numbers}\nS\n").into_bytes()
}

pub(super) fn serve(which: &str) {
    let (kind, side) = which.split_once('-').unwrap();
    if kind == "bell" {
        return bells::serve(side);
    }
    match side {
        "cpp" | "quiet" | "file" => {
            let path = std::env::var_os("ROOM_TIMERS").expect("ROOM_TIMERS is not set");
            let mut program = if side == "file" {
                let folder = conformance::scratch_for_process("room-timers");
                std::fs::create_dir(folder.join("world")).unwrap();
                std::fs::write(folder.join("world/Bank"), record(kind == "river")).unwrap();
                Program::start(std::process::Command::new(path).current_dir(folder))
            } else {
                Program::new(path.as_ref())
            };
            let start = if side == "quiet" { "quiet" } else { kind };
            drive(|action| {
                let read = program.ask(if action == "reset" { start } else { action });
                let &[on, player, monster, waiting, looks, fresh, repeat, rode] =
                    &numbers(&read)[..]
                else {
                    panic!("{action}: {read}");
                };
                json!({
                    "rode": rode != 0, "on": on != 0, "player": player != 0, "monster": monster != 0,
                    "waiting": waiting, "looks": looks, "fresh": fresh != 0, "repeat": repeat != 0,
                })
            });
        }
        "rust" | "late" | "reading" | "old" => {
            let mut run = None;
            drive(|action| {
                if action == "reset" {
                    run = Some((Bank::new(kind == "river"), Heart::start(NOW)));
                }
                let (bank, heart) = run.as_mut().unwrap();
                let action = if side == "old" && action == "reads_again" {
                    "reset"
                } else {
                    action
                };
                bank.step(action, heart, side == "late")
            });
        }
        _ => panic!("no such room timers: {which}"),
    }
}

fn drive(mut step: impl FnMut(&str) -> Value) {
    let mut seen = Value::Null;
    steps::serve(|request| {
        let action = request.map_or("reset", |(name, _)| name);
        let enabled = match action {
            "reset" | "tick" | "arrives" | "beast" | "empty" | "change" => true,
            "reads_again" | "rearms" => seen["on"] == true && seen["waiting"] == 1,
            "clears" => seen["player"] == true && seen["waiting"] == 1,
            "rides" => seen["on"] == true,
            "rebuild" => seen["player"] == false && seen["monster"] == false,
            "repeats" | "blocked" => seen["waiting"] == 1,
            "returns" | "replaces" => {
                seen["waiting"] == 1 && seen["player"] == true && seen["on"] == true
            }
            _ => panic!("no such step: {action}"),
        };
        if enabled {
            seen = step(action);
        }
        (enabled, seen.clone())
    });
}

struct Bank {
    world: World,
    player: CharacterId,
    monster: CharacterId,
    source: RoomId,
    bank: RoomId,
    river: bool,
    random: Lowest,
    looks: usize,
    back: bool,
    rebuild: bool,
    late: bool,
    editing: bool,
}

impl Bank {
    fn new(river: bool) -> Self {
        let arrives = |who: &str, body| Character {
            room: Some(1),
            name: who.into(),
            words: who.into(),
            body,
            position: Position::Standing as i64,
            ..Character::default()
        };
        let land = Land {
            rooms: vec![
                Room {
                    exits: vec![(
                        Direction::North,
                        Exit {
                            to: 2,
                            flags: 3,
                            ..Exit::default()
                        },
                    )],
                    ..Room::default()
                },
                Room::default(),
            ],
            characters: vec![
                Character {
                    groups: 1 << Group::Redit as u32,
                    ..arrives("Sedge", 0)
                },
                arrives("Heron", ACT_ISNPC),
            ],
            ..Land::default()
        };
        let ours = Ours::new(&land);
        let mut game = Bank {
            world: ours.world,
            player: ours.characters[0],
            monster: ours.characters[1],
            source: ours.rooms[0],
            bank: ours.rooms[1],
            river,
            random: Lowest,
            looks: 0,
            back: false,
            rebuild: false,
            late: false,
            editing: false,
        };
        game.settings(true, false, false);
        game
    }

    fn settings(&mut self, on: bool, repeat: bool, blocked: bool) {
        let room = self.world.room_mut(self.source).unwrap();
        let to = RoomNumber(if blocked { 1 } else { 2 });
        if self.river {
            room.sector = Sector::WaterNoSwim.into();
            room.river = Some(River {
                speed: i8::from(on),
                direction: 0,
            });
            room.exits[Direction::North].as_mut().unwrap().to = to;
            for who in [self.player, self.monster] {
                let mut effects = self.world.effects_mut(who).unwrap();
                let flies = Flags::affected(AffectFlags::FLYING);
                if repeat {
                    effects.set(Unbound::split(flies).0);
                } else {
                    effects.clear(flies);
                }
            }
        } else {
            let mut flags = TeleportFlags::LOOK;
            if repeat {
                flags = flags.with(TeleportFlags::RANDOM);
            }
            room.teleport = Some(Teleport {
                to,
                time: i8::from(on),
                flags,
                count: 0,
            });
        }
    }

    fn on(&self) -> bool {
        let room = self.world.room(self.source).unwrap();
        if self.river {
            room.river.unwrap().speed != 0
        } else {
            room.teleport.unwrap().time != 0
        }
    }

    fn read_bank(&mut self) {
        let (who, source) = (self.player, self.source);
        building::rload(self, who, b"1 1 Bank");
        assert_eq!(self.world.find_room(RoomNumber(1)), Some(source));
        assert_eq!(self.world.room(source).unwrap().name.as_bytes(), b"Changed");
    }

    fn replace(&mut self) {
        let old = self.world.remove_room(self.source).unwrap();
        self.source = self.world.enter_room(old).unwrap();
        self.settings(true, false, false);
    }

    fn waiting(&self, heart: &Heart<Timer>) -> usize {
        let timers = heart.timers().waiting();
        timers
            .filter(|(_, t)| matches!(t, Timer::Room(_)) && t.is_there(&self.world))
            .count()
    }

    fn rings(&mut self, heart: &mut Heart<Timer>) {
        heart.hears(&mut self.world);
        let expected = self.waiting(heart);
        let mut heard = 0;
        for _ in 0..PULSES_IN_AN_HOUR {
            heart.begin(NOW);
            while let Some(event) = heart.next(&mut self.world) {
                if let Event::Timer {
                    what: Timer::Room(timer),
                    ..
                } = event
                {
                    heard += 1;
                    carries_on(self, timer);
                }
            }
            if heard >= expected {
                break;
            }
        }
        assert_eq!(heard, expected);
    }

    fn occupied_by(&mut self, next: Option<CharacterId>) {
        let (source, bank) = (self.source, self.bank);
        for who in [self.player, self.monster] {
            if self.world.room_of(who) == Some(source) {
                come_into(self, who, bank).unwrap();
            }
        }
        if let Some(who) = next {
            come_into(self, who, source).unwrap();
        }
    }

    fn step(&mut self, action: &str, heart: &mut Heart<Timer>, late: bool) -> Value {
        let source = self.source;
        let mut rode = false;
        self.looks = 0;
        self.rebuild = action == "replaces";
        self.back = action == "returns" || self.rebuild;
        self.late = late && self.rebuild;
        match action {
            "reset" => {}
            "reads_again" | "rearms" => {
                self.read_bank();
                if action == "rearms" {
                    self.occupied_by(Some(self.player));
                }
            }
            "clears" => {
                let player = self.player;
                let void = self
                    .world
                    .makes_a_room(RoomNumber::VOID)
                    .unwrap_or_else(|there| there.0);
                self.editing = true;
                building::edit(self, player, b"tele 0 0 0");
                self.editing = false;
                self.rings(heart);
                assert_eq!(self.world.room_of(player), Some(void));
                // As in the other walks, restore the bank as the next destination.
                self.settings(false, false, false);
            }
            "rebuild" => self.replace(),
            "rides" => {
                let (mount, rider) = (self.monster, self.player);
                come_into(self, mount, source).unwrap();
                come_into(self, rider, source).unwrap();
                let flies = Flags::affected(AffectFlags::FLYING);
                self.world
                    .effects_mut(rider)
                    .unwrap()
                    .set(Unbound::split(flies).0);
                self.world.ride(rider, mount).unwrap();
                self.rings(heart);
                let is = self.world.character(rider).unwrap();
                rode = self.world.mount(rider) == Some(mount)
                    && self.world.rider(mount) == Some(rider)
                    && is.life().position().known() == Some(Position::Mounted);
                let _ = self.world.dismount(rider, Position::Standing);
                self.world.effects_mut(rider).unwrap().clear(flies);
            }
            "arrives" => self.occupied_by(Some(self.player)),
            "beast" => self.occupied_by(Some(self.monster)),
            "empty" => self.occupied_by(None),
            "change" => self.settings(!self.on(), false, false),
            "tick" | "repeats" | "blocked" | "returns" | "replaces" => {
                self.settings(self.on(), action == "repeats", action == "blocked");
                self.rings(heart);
                self.settings(self.on(), false, false);
            }
            _ => unreachable!(),
        }
        assert_eq!(heart.check(&mut self.world), Vec::<String>::new());
        assert_eq!(self.world.check(), Vec::<String>::new());
        json!({
            "rode": rode, "on": self.on(), "fresh": self.source != source, "looks": self.looks,
            "player": self.world.room_of(self.player) == Some(self.source),
            "monster": self.world.room_of(self.monster) == Some(self.source),
            "waiting": self.waiting(heart), "repeat": action == "repeats",
        })
    }
}

impl building::Editing for Bank {
    fn writes_in_room(&mut self, _: CharacterId, _: building::RoomText) {
        unreachable!("this history never edits text")
    }

    fn stops_writing_in(&mut self, _: &building::Replaced) {}
}

impl Reading for Bank {
    fn rooms_in(&mut self, source: &Source) -> Option<Vec<u8>> {
        assert!(source.parts().map(|name| name.bytes()).eq([&b"Bank"[..]]));
        Some(record(self.river))
    }
}

impl Arrives for Bank {
    fn look(&mut self, who: CharacterId) {
        self.looks += 1;
        if self.looks != 1 || !self.back {
            return;
        }
        if self.rebuild {
            self.replace();
        }
        if self.late {
            self.settings(false, false, false);
        }
        let source = self.source;
        come_into(self, who, source).unwrap();
        if self.late {
            self.settings(true, false, false);
        }
    }

    fn die(&mut self, _: CharacterId) {
        unreachable!("the bank is safe")
    }
}

impl Sweeps for Bank {
    fn wake(&mut self, zone: ZoneNumber) {
        // The game asks before every mortal arrival, including open zones.
        assert!(self.world.is_open(zone));
    }
}

impl View for Bank {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Bank {
    fn attention(&self, who: CharacterId) -> Attention {
        if self.editing && who == self.player {
            Attention::Reads
        } else {
            Attention::Away
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        if self.editing {
            vec![self.player]
        } else {
            Vec::new()
        }
    }

    fn send(&mut self, _: CharacterId, _: &[u8]) {}

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {
        unreachable!("nobody watches")
    }

    fn keep(&mut self, _: LogLine<'_>) {}
}

impl Chances for Bank {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Bank {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}
