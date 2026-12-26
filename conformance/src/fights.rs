//! Who fights and who charges whom, in the C++ server (`drive/combat.c`) and in the `World` of
//! `game`: what somebody does, and what is so afterwards.

use game::skills::Skill;
use game::world::live::{CharacterId, RoomId, Settled, Things, Turn, World};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber};
use rules::position::Position;

use crate::combat::number::ACT_ISNPC;
use crate::combat::{Answer, Event, Server};
use crate::places::{Lowest, blank};
use crate::world::{NOW, small};

/// The first who came is 0.
pub type Who = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Somebody comes into the first of the two rooms.
    Come,
    /// Somebody goes to the other room.
    Move(Who),
    Begin(Who, Who),
    Stop(Who),
    /// Somebody is to charge somebody after the next round, and nobody whom they meant to before.
    Charge(Who, Who),
    /// Somebody charges nobody any more.
    Halt(Who),
    /// Somebody gets onto somebody. That does not end by itself, so they stay where they are.
    Ride(Who, Who),
    /// Somebody dies, and lies there until they leave. The C++ server cannot do this one: there they
    /// are gone when it is told.
    Die(Who),
    Leave(Who),
    /// A round begins.
    Round,
    /// Whoever is next has their turn.
    Turn,
    /// The round is over: all have had their turn.
    End,
}

/// What came of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Refused,
    Done,
    /// Somebody had their turn, and struck this one, if anybody.
    Turn(Who, Option<Who>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    /// 0 or 1.
    pub room: usize,
    pub is_dead: bool,
    pub position: i64,
    /// Whom they fight or charge.
    pub aims_at: Option<Who>,
}

/// All that is so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// `None` for who is gone.
    pub people: Vec<Option<Body>>,
    /// All who fight or charge. Whoever began last is first.
    pub list: Vec<Who>,
    /// Those of them who wait for their turn in this round.
    pub waiting: Vec<Who>,
    /// All who charge, and whom. Whoever began last is first.
    pub charges: Vec<(Who, Who)>,
}

pub trait Side {
    fn step(&mut self, step: Step) -> Outcome;
    fn seen(&self) -> &Seen;
}

const NOBODY: Seen = Seen {
    people: Vec::new(),
    list: Vec::new(),
    waiting: Vec::new(),
    charges: Vec::new(),
};

// ---- The C++ server ----

/// Whether a round goes on in the server, and waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Round {
    None,
    /// The next request begins it: perform_violence starts with the first turn.
    Due,
    Waits,
}

pub struct Cpp {
    server: Server,
    round: Round,
    seen: Seen,
}

/// So many hit points that no blow matters.
const HEALTHY: i32 = 30_000;
/// `POSITION_DEAD`
const DEAD: i64 = 0;

impl Cpp {
    pub fn new(mut server: Server) -> Cpp {
        for request in ["new", "room 0 0", "room 0 0", "steps"] {
            server.set(request);
        }
        Cpp {
            server,
            round: Round::None,
            seen: NOBODY,
        }
    }

    /// Gives the server back, to begin again.
    pub fn server(mut self) -> Server {
        self.server.set("new");
        if self.round == Round::Waits {
            self.server.does("on");
        }
        self.server
    }

    fn look(&mut self, answer: &Answer) {
        let seen = &answer.seen;
        let known =
            |all: &[Option<Who>]| all.iter().map(|one| one.expect("somebody there")).collect();
        let people = seen.characters.iter().map(|body| {
            let body = body.as_ref()?;
            Some(Body {
                room: body.room.expect("a room"),
                is_dead: body.position == DEAD,
                position: body.position,
                aims_at: body.fights,
            })
        });
        self.seen = Seen {
            people: people.collect(),
            list: known(&seen.combat),
            // Once a round is due, all who fight wait for it.
            waiting: known(match self.round {
                Round::Due => &seen.combat,
                Round::None | Round::Waits => &seen.waiting,
            }),
            charges: known(&seen.charging)
                .into_iter()
                .map(|who: Who| (who, seen.body(who).charges.expect("whom they charge")))
                .collect(),
        };
    }

    /// The server goes on with the round, up to the end of the next turn.
    fn goes_on(&mut self) -> Outcome {
        for (who, body) in self.seen.people.iter().enumerate() {
            if body.is_some() {
                self.server.set(format_args!("be {who} hit {HEALTHY}"));
            }
        }
        let request = match self.round {
            Round::None => return Outcome::Refused,
            Round::Due => "round",
            Round::Waits => "on",
        };
        let answer = self.server.does(request);
        let who = answer.seen.turn;
        self.round = who.map_or(Round::None, |_| Round::Waits);
        self.look(&answer);
        let Some(who) = who else {
            return Outcome::Done;
        };
        let struck = answer.events.iter().find_map(|event| match event {
            Event::Act { actor, other, .. } if *actor == Some(who) => *other,
            _ => None,
        });
        Outcome::Turn(who, struck)
    }
}

impl Side for Cpp {
    fn step(&mut self, step: Step) -> Outcome {
        match step {
            Step::Come => {
                let who = self.seen.people.len();
                self.server.set("character 0");
                self.server.set(format_args!("be {who} body {ACT_ISNPC}"));
            }
            Step::Move(who) => {
                let room = self.seen.people[who].expect("somebody there").room;
                self.server.set(format_args!("go {who} {}", 1 - room));
            }
            Step::Begin(who, whom) => {
                self.server.does(format_args!("start {who} {whom}"));
            }
            Step::Stop(who) => {
                self.server.does(format_args!("stop {who}"));
            }
            Step::Charge(who, whom) => {
                self.server.does(format_args!("charge {who} {whom}"));
            }
            Step::Halt(who) => {
                self.server.does(format_args!("halt {who}"));
            }
            Step::Ride(who, mount) => {
                self.server.set(format_args!("mount {who} {mount}"));
                // No blow makes them fall.
                self.server
                    .set(format_args!("be {who} skill_{} 255", Skill::Ride.number()));
                self.server.set(format_args!(
                    "be {who} position {}",
                    Position::Mounted as i8
                ));
            }
            Step::Die(_) => return Outcome::Refused,
            // Half of them leave as the dead do.
            Step::Leave(who) if who % 2 == 1 => {
                self.server.does(format_args!("die {who}"));
            }
            Step::Leave(who) => {
                self.server.does(format_args!("leave {who}"));
            }
            Step::Round => self.round = Round::Due,
            Step::Turn => return self.goes_on(),
            Step::End => {
                return match self.goes_on() {
                    Outcome::Done => Outcome::Done,
                    // Somebody has a turn who does not wait for one.
                    _ => Outcome::Refused,
                };
            }
        }
        let answer = self.server.does("see");
        self.look(&answer);
        Outcome::Done
    }

    fn seen(&self) -> &Seen {
        &self.seen
    }
}

// ---- The Rust world ----

pub struct Rust {
    world: World,
    rooms: [RoomId; 2],
    people: Vec<CharacterId>,
    /// Of those who lie there.
    deaths: Vec<Settled>,
    charges: bool,
    /// Whoever has a turn and is apart from the other one fights on: a mistake.
    from_afar: bool,
    seen: Seen,
}

impl Rust {
    /// About those who fight, or those who charge.
    pub fn new(charges: bool, from_afar: bool) -> Rust {
        let monster =
            "#1\nbody~\na body~\nA body.\n~\n~\n0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n";
        let world = World::new(small(monster));
        let rooms = [1, 2].map(|number| world.find_room(RoomNumber(number)).expect("a room"));
        Rust {
            world,
            rooms,
            people: Vec::new(),
            deaths: Vec::new(),
            charges,
            from_afar,
            seen: NOBODY,
        }
    }

    pub fn again(&self) -> Rust {
        Rust::new(self.charges, self.from_afar)
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    fn turn(&mut self) -> Option<Outcome> {
        let world = &mut self.world;
        let (who, struck) = if self.charges {
            let who = world.next_charger()?;
            let whom = world.stop_charge(who).expect("they charge somebody");
            let is_there = world
                .character(whom)
                .is_some_and(|one| !one.life().is_dead());
            let meet = is_there && world.room_of(who) == world.room_of(whom);
            (who, meet.then_some(whom))
        } else {
            match world.next_turn()? {
                Turn::Strikes(who, whom) => (who, Some(whom)),
                Turn::Apart(who, _) => {
                    if !self.from_afar {
                        world.stop_fight(who);
                    }
                    (who, None)
                }
            }
        };
        let place = |who| self.people.iter().position(|one| *one == who);
        let struck = struck.map(|whom| place(whom).expect("one of them"));
        Some(Outcome::Turn(place(who).expect("one of them"), struck))
    }

    fn does(&mut self, step: Step) -> Option<Outcome> {
        let world = &mut self.world;
        let is_done = match step {
            Step::Come => {
                let who = world
                    .new_monster(MonsterNumber(1), NOW, &mut Lowest)
                    .unwrap();
                let _ = world.enter(who, self.rooms[0]).unwrap();
                self.people.push(who);
                true
            }
            Step::Move(who) => {
                let who = self.people[who];
                let is_dead = world.character(who)?.life().is_dead();
                let there = self.rooms[usize::from(world.room_of(who) == Some(self.rooms[0]))];
                !is_dead && world.enter(who, there).is_ok()
            }
            Step::Begin(who, whom) => {
                let (who, whom) = (self.people[who], self.people[whom]);
                let begins = if self.charges {
                    world.charge(who, whom, Direction::North)
                } else {
                    world.start_fight(who, whom)
                };
                begins.is_ok()
            }
            Step::Stop(who) if self.charges => world.stop_charge(self.people[who]).is_some(),
            Step::Stop(who) => world.stop_fight(self.people[who]).is_some(),
            Step::Charge(who, whom) => world
                .charge(self.people[who], self.people[whom], Direction::North)
                .is_ok(),
            Step::Halt(who) => world.stop_charge(self.people[who]).is_some(),
            Step::Ride(who, mount) => world.ride(self.people[who], self.people[mount]).is_ok(),
            Step::Die(who) => {
                let death = world.kill(self.people[who])?;
                self.deaths.push(death.unrewarded());
                true
            }
            Step::Leave(who) => {
                let who = self.people[who];
                match self.deaths.iter().position(|death| death.who() == who) {
                    Some(place) => {
                        let death = self.deaths.remove(place);
                        world
                            .bury(death, blank(ItemNumber::NONE), &mut Lowest)
                            .is_some()
                    }
                    None => world.extract_unsaved(who, Things::Go).is_ok(),
                }
            }
            Step::Round if self.charges => {
                world.start_charges();
                true
            }
            Step::Round => {
                world.start_round();
                true
            }
            Step::Turn => return self.turn(),
            Step::End => self.seen.waiting.is_empty() && self.turn().is_none(),
        };
        is_done.then_some(Outcome::Done)
    }
}

impl Side for Rust {
    fn step(&mut self, step: Step) -> Outcome {
        let outcome = self.does(step).unwrap_or(Outcome::Refused);
        let world = &self.world;
        let place = |who| self.people.iter().position(|one| *one == who);
        let place = |who| place(who).expect("one of them");
        let people = self.people.iter().map(|who| {
            let life = world.character(*who)?.life();
            let aims_at = if self.charges {
                world.charged_by(*who)
            } else {
                world.opponent(*who)
            };
            Some(Body {
                room: usize::from(world.room_of(*who) != Some(self.rooms[0])),
                is_dead: life.is_dead(),
                position: life.position().number().into(),
                aims_at: aims_at.map(place),
            })
        });
        let (list, waiting): (Vec<_>, Vec<_>) = if self.charges {
            let list = world.charges().map(|(who, _)| who);
            (list.collect(), world.waiting_to_charge().collect())
        } else {
            let list = world.fights().map(|(who, _)| who);
            (list.collect(), world.waiting().collect())
        };
        self.seen = Seen {
            people: people.collect(),
            list: list.into_iter().map(place).collect(),
            waiting: waiting.into_iter().map(place).collect(),
            charges: world
                .charges()
                .map(|(who, whom)| (place(who), place(whom)))
                .collect(),
        };
        // Those who lie there are not seen to yet: that is all that may be wrong.
        let wrong = world.check();
        assert_eq!(wrong.len(), self.deaths.len(), "{wrong:?}");
        outcome
    }

    fn seen(&self) -> &Seen {
        &self.seen
    }
}
