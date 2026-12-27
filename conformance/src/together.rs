//! Magic that goes on by itself, in the land of [`telling`](crate::telling): enforest and inferno, which
//! several cast together, and the pulses after it.

use game::calendar::UnixTime;
use game::pulse::{Event as Due, Heart};
use game::skills::Skill;
use game::spells::together;
use game::world::flags::RoomFlags;
use game::world::live::Timer;

use crate::telling::{Event, Ours, Scene, Server, Way};
use crate::world::NOW;

/// The sector of a room and its `ROOM_*`.
pub type Ground = (i64, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Casts(Skill, usize),
    /// Somebody comes into a room.
    Comes(usize, usize),
    /// Somebody leaves the world.
    Goes(usize),
    Pulses(u32),
    Lays(usize, &'static str),
    /// A single pulse so many seconds after the last.
    Seconds(u8),
    /// A god says whether this room is indoors.
    IsIndoors(usize, bool),
}

/// What each server can do.
pub trait Side {
    /// What everybody reads of it. What the log and the gods hear of an inferno is left out.
    fn does(&mut self, step: Step) -> Vec<Event>;
    fn grounds(&mut self) -> Vec<Ground>;
}

fn is_read(event: &Event) -> bool {
    match event {
        Event::Log(_) => false,
        Event::Read(_, text) => !String::from_utf8_lossy(text.as_bytes()).contains("Inferno check"),
        _ => true,
    }
}

impl Side for Server {
    fn does(&mut self, step: Step) -> Vec<Event> {
        let mut read = match step {
            Step::Casts(spell, who) => self.events(&format!("casts {} {who}", spell.number())),
            Step::Comes(who, room) => self.come(Way::Alone, who, room),
            Step::Goes(who) => self.leaves(who),
            Step::Pulses(pulses) => self.events(&format!("pulses {pulses}")),
            Step::Seconds(seconds) => self.events(&format!("later {seconds}")),
            Step::Lays(who, argument) => {
                let text = crate::commands::hex(argument.as_bytes());
                self.events(&format!("do trap {who} {text}"))
            }
            Step::IsIndoors(room, is) => {
                self.0.tell(&format!("indoors {room} {}", i64::from(is)));
                Vec::new()
            }
        };
        read.retain(is_read);
        read
    }

    fn grounds(&mut self) -> Vec<Ground> {
        serde_json::from_str(&self.0.ask("grounds")).expect("two numbers for each room")
    }
}

/// The Rust one, and its heart.
pub struct Together<'a> {
    ours: Ours<'a>,
    heart: Heart<Timer>,
}

impl<'a> Together<'a> {
    pub fn new(scene: &'a Scene) -> Together<'a> {
        Together {
            ours: Ours::new(scene),
            heart: Heart::start(NOW),
        }
    }

    fn pulse(&mut self, after: u8) {
        let now = self.heart.now().0 + i64::from(after);
        self.heart.begin(UnixTime(now));
        while let Some(due) = self.heart.next(&mut self.ours.land.world) {
            if let Due::Timer {
                what: Timer::Rite(rite),
                ..
            } = due
            {
                let aura = together::goes_on(&mut self.ours, rite);
                assert!(aura.is_none(), "nobody has one here");
            }
        }
    }
}

impl Side for Together<'_> {
    fn does(&mut self, step: Step) -> Vec<Event> {
        let mut read = match step {
            Step::Casts(spell, who) => {
                let who = self.ours.land.characters[who];
                match spell {
                    Skill::Enforest => together::enforest(&mut self.ours, who),
                    Skill::Inferno => together::call_fire(&mut self.ours, who),
                    spell => unreachable!("nobody casts {spell:?} here"),
                }
                self.ours.happened()
            }
            Step::Comes(who, room) => self.ours.come(Way::Alone, who, room),
            Step::Goes(who) => self.ours.leaves(who),
            Step::Pulses(pulses) => {
                (0..pulses).for_each(|_| self.pulse(0));
                self.ours.happened()
            }
            Step::Seconds(after) => {
                self.pulse(after);
                self.ours.happened()
            }
            Step::Lays(who, argument) => {
                let who = self.ours.land.characters[who];
                together::lay(&mut self.ours, who, argument.as_bytes());
                self.ours.happened()
            }
            Step::IsIndoors(room, is) => {
                let room = self.ours.land.rooms[room];
                let room = self.ours.land.world.room_mut(room).expect("no room goes");
                room.flags = match is {
                    true => room.flags.with(RoomFlags::INDOORS),
                    false => room.flags.without(RoomFlags::INDOORS),
                };
                Vec::new()
            }
        };
        // One more timer than there is magic, or one less, would be here for ever.
        assert_eq!(self.ours.land.world.check(), Vec::<String>::new());
        if matches!(step, Step::Lays(..) | Step::Seconds(..)) {
            assert_eq!(
                self.heart.check(&mut self.ours.land.world),
                Vec::<String>::new()
            );
        }
        read.retain(is_read);
        read
    }

    fn grounds(&mut self) -> Vec<Ground> {
        let rooms = self.ours.land.rooms.iter();
        let grounds = rooms.map(|room| {
            let room = self.ours.land.world.room(*room).expect("no room goes");
            (room.sector.number().into(), room.flags.0)
        });
        grounds.collect()
    }
}
