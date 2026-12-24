//! Who lives, who has died and what is in their corpse, in the C++ server (`drive/combat.c`) and in
//! the `World` of `game`: some people, to whom one step after the other happens.

use std::collections::BTreeMap;

use game::effects::change::Flags;
use game::world::code::Coded;
use game::world::flags::AffectFlags;
use game::world::live::{
    CharacterId, Counting, Death, Item, ItemId, Life, Newcomer, Place, RoomId, Slot, World,
};
use game::world::number::{ItemNumber, RoomNumber};
use rules::position::Position;

use crate::combat::number::{ACT_ISNPC, AFF_PARALYSIS, ITEM_TRASH, TYPE_HIT};
use crate::combat::{Answer, Server};
use crate::places::{Lowest, MONSTER, definitions};

/// Somebody or something, by the order in which they came.
pub type Who = usize;
pub type What = usize;

/// The hit points that everybody has at first, and at most.
pub const HEALTHY: i32 = 5;
/// What `spell_cure_light` gives back at least.
const CURE: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Come(Comes),
    /// They get something new, in their hands or in this slot.
    Give(Who, Option<usize>),
    Hurt(Who, i32),
    /// One cure, and more until they have hit points.
    Heal(Who),
    /// They die, and not of a blow.
    End(Who),
    Leave(Who),
    /// Somebody sees to a death: with a corpse, or they wake.
    Bury(Who),
    Wake(Who),
}

/// Somebody new, with all their hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comes {
    /// The number of their position: files have monsters who lie there as if they were wounded.
    pub position: i8,
    pub paralysed: bool,
}

/// Whoever comes to the model.
pub const STANDING: Comes = Comes {
    position: 8,
    paralysed: false,
};

/// What becomes of a death.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing, until [`Step::Bury`] or [`Step::Wake`]. The C++ server cannot wait.
    Later,
    Corpse,
    /// They wake in the arena. In the C++ server only players do.
    Arena,
}

/// What came of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It is not for them, and changed nothing.
    Refused,
    /// So often somebody got experience for a death.
    Done { paid: usize },
}

/// What is so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// None is gone.
    pub people: Vec<Option<Body>>,
    /// Each corpse that there is, with what is in it, first to last.
    pub corpses: Vec<(Who, Vec<What>)>,
    /// None is a place where nothing should be.
    pub things: Vec<Option<Whose>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub hit_points: i64,
    /// Its number, with that of standing for all above it that wounds do not decide: whether they
    /// fight is not in `World` yet.
    pub position: i64,
}

impl Body {
    fn new(hit_points: i64, position: i64) -> Body {
        let number = |position: Position| i64::from(Coded::from(position).number());
        let is_down = position <= number(Position::Stunned);
        Body {
            hit_points,
            position: if is_down {
                position
            } else {
                number(Position::Standing)
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    With(Who),
    InCorpseOf(Who),
}

pub enum Side {
    Cpp(Box<Cpp>),
    Rust(Box<Rust>),
}

impl Side {
    pub fn step(&mut self, step: Step) -> Outcome {
        match self {
            Side::Cpp(cpp) => cpp.step(step),
            Side::Rust(rust) => rust.step(step),
        }
    }

    pub fn seen(&self) -> Seen {
        match self {
            Side::Cpp(cpp) => cpp.seen(),
            Side::Rust(rust) => rust.seen(),
        }
    }
}

// ---- The C++ server -------------------------------------------------------------------------

/// Somebody of whom the others die is there from the beginning, a player whom nothing hurts. So
/// everybody else has the number after their own there.
pub struct Cpp {
    server: Server,
    next: Next,
    now: Answer,
    /// The numbers of the things among all items, of which corpses are some.
    things: Vec<What>,
}

/// ARENA of structs.h.
const ARENA: i64 = 1 << 15;
const KILLER: usize = 0;

impl Cpp {
    pub fn new(mut server: Server, next: Next) -> Cpp {
        assert_ne!(next, Next::Later, "nothing comes between in the C++ server");
        let flags = if next == Next::Arena { ARENA } else { 0 };
        server.set("new");
        server.set(format_args!("room {flags} 0"));
        server.set("character 0");
        // Whoever is tired hits less hard.
        server.set(format_args!("be {KILLER} max_move 1000"));
        server.set(format_args!("be {KILLER} move 1000"));
        let now = server.does("see");
        Cpp {
            server,
            next,
            now,
            things: Vec::new(),
        }
    }

    /// The server, for the next one.
    pub fn server(self) -> Server {
        self.server
    }

    /// Whether a step makes sense the C++ functions leave to their callers: no step may be about
    /// somebody who is gone.
    pub fn step(&mut self, step: Step) -> Outcome {
        // The lowest of all draws: no blow is a lucky one, and no head falls.
        self.server.set(format_args!("choices{}", " 0".repeat(100)));
        let request = match step {
            Step::Come(new) => {
                let who = self.now.seen.characters.len();
                self.server.set("character 0");
                if self.next != Next::Arena {
                    self.server.set(format_args!("be {who} body {ACT_ISNPC}"));
                }
                self.server.set(format_args!("be {who} experience 1000"));
                self.server.set(format_args!("be {who} max_hit {HEALTHY}"));
                self.server.set(format_args!("be {who} hit {HEALTHY}"));
                let Comes {
                    position,
                    paralysed,
                } = new;
                self.server
                    .set(format_args!("be {who} position {position}"));
                let flags = if paralysed { AFF_PARALYSIS } else { 0 };
                self.server.set(format_args!("be {who} affected {flags}"));
                "see".to_owned()
            }
            Step::Give(who, slot) => {
                let what = self.now.seen.items.len();
                self.server
                    .set(format_args!("item {ITEM_TRASH} 0 0 0 0 0 0 1"));
                match slot {
                    Some(slot) => self
                        .server
                        .set(format_args!("wear {what} {} {slot}", who + 1)),
                    None => self.server.set(format_args!("carry {what} {}", who + 1)),
                }
                self.things.push(what);
                "see".to_owned()
            }
            Step::Hurt(who, by) => format!("damage {KILLER} {} {by} {TYPE_HIT}", who + 1),
            Step::Heal(who) => {
                loop {
                    self.now = self.server.does(format_args!("cure {}", who + 1));
                    if self.now.seen.body(who + 1).hit > 0 {
                        break;
                    }
                }
                "see".to_owned()
            }
            Step::End(who) => format!("die {}", who + 1),
            Step::Leave(who) => format!("leave {}", who + 1),
            Step::Bury(_) | Step::Wake(_) => return Outcome::Refused,
        };
        self.now = self.server.does(request);
        let gains = self.now.parts("experience");
        Outcome::Done {
            paid: gains.iter().filter(|gain| gain[1] > 0).count(),
        }
    }

    /// One cure for somebody who can have no more than `most` hit points now.
    pub fn cure(&mut self, who: usize, most: i32) {
        let who = who + 1;
        self.server.set(format_args!("choices{}", " 0".repeat(100)));
        self.server.set(format_args!("be {who} max_hit {most}"));
        self.now = self.server.does(format_args!("cure {who}"));
        self.server.set(format_args!("be {who} max_hit {HEALTHY}"));
    }

    /// An hour passes, and nobody can have more than `most` hit points now. With it, what each of
    /// them gained: None for those whom an hour does not help. `luck` is for what the server draws.
    pub fn hour(&mut self, most: i32, luck: u8) -> Vec<Option<i32>> {
        let before = self.now.seen.characters.iter().map(Option::as_ref);
        let before: Vec<_> = before.skip(1).map(|one| one.map(|one| one.hit)).collect();
        let there = |who: &usize| before[*who].is_some();
        for who in (0..before.len()).filter(there) {
            self.server
                .set(format_args!("be {} max_hit {most}", who + 1));
        }
        let lucky = format!(" {luck}").repeat(100);
        self.server.set(format_args!("choices{lucky}"));
        self.now = self.server.does("hour");
        for who in (0..before.len()).filter(there) {
            self.server
                .set(format_args!("be {} max_hit {HEALTHY}", who + 1));
        }
        let limits = self.now.parts("limit");
        let gain = |(who, before): (usize, &Option<i64>)| {
            let limit = limits.iter().find(|limit| limit[0] == who as i64 + 1)?;
            assert_eq!(limit[2], i64::from(most.max(1)), "nobody has less");
            Some(i32::try_from(limit[1] - (*before)?).expect("a small gain"))
        };
        before.iter().enumerate().map(gain).collect()
    }

    pub fn seen(&self) -> Seen {
        let seen = &self.now.seen;
        let bodies = seen.characters.iter().skip(1);
        let bodies = bodies.map(|body| body.as_ref().map(|one| Body::new(one.hit, one.position)));
        let corpse_of = |what: What| {
            let short = &seen.items[what].as_ref()?.short;
            let who: usize = short.strip_prefix("the corpse of Body")?.parse().ok()?;
            Some(who - 1)
        };
        let ours = |what: &What| self.things.iter().position(|thing| thing == what);
        let corpse = |what: What| {
            let who = corpse_of(what)?;
            let inside = seen.thing(what).items.iter();
            Some((who, inside.filter_map(ours).collect()))
        };
        let whose = |what: &What| {
            let thing = seen.items[*what].as_ref()?;
            let inside = thing.within.and_then(corpse_of).map(Whose::InCorpseOf);
            inside.or(thing.by.or(thing.on).map(|who| Whose::With(who - 1)))
        };
        Seen {
            people: bodies.collect(),
            corpses: (0..seen.items.len()).filter_map(corpse).collect(),
            things: self.things.iter().map(whose).collect(),
        }
    }
}

// ---- The Rust world -------------------------------------------------------------------------

pub struct Rust {
    world: World,
    room: RoomId,
    next: Next,
    people: Vec<CharacterId>,
    things: Vec<ItemId>,
    corpses: Vec<(Who, ItemId)>,
    /// Those that nobody has seen to yet.
    deaths: BTreeMap<Who, Death>,
}

impl Rust {
    pub fn new(next: Next) -> Rust {
        let world = World::new(definitions().clone());
        Rust {
            room: world.find_room(RoomNumber(1)).expect("a room"),
            world,
            next,
            people: Vec::new(),
            things: Vec::new(),
            corpses: Vec::new(),
            deaths: BTreeMap::new(),
        }
    }

    /// Every step is tried, also one about the dead or about somebody who is gone, and that must
    /// change nothing.
    pub fn step(&mut self, step: Step) -> Outcome {
        let before = self.seen();
        let (done, paid) = self.tries(step);
        if !done {
            assert_eq!(
                self.seen(),
                before,
                "{step:?} was refused and did something"
            );
            return Outcome::Refused;
        }
        if self.deaths.is_empty() {
            assert_eq!(self.world.check(), Vec::<String>::new());
        }
        Outcome::Done { paid: paid.into() }
    }

    /// Whether it was for them, and whether somebody gets experience.
    fn tries(&mut self, step: Step) -> (bool, bool) {
        match step {
            Step::Come(new) => {
                self.come(new);
                (true, false)
            }
            Step::Give(who, slot) => {
                if !self.is_alive(who) {
                    return (false, false);
                }
                let thing = Item::new(ItemNumber::NONE);
                let thing = self.world.enter_item(thing, Counting::Changes);
                let one = self.people[who];
                let place = slot.map_or(Place::Carried(one), |slot| {
                    Place::Worn(one, Slot::from_number(slot).expect("a slot"))
                });
                self.world.put(thing, place).expect("a free place");
                self.things.push(thing);
                (true, false)
            }
            Step::Hurt(who, by) => {
                let alive = self.is_alive(who);
                let death = self.world.hurt(self.people[who], by);
                let died = death.is_some();
                self.dies(who, death);
                // The death is what buys the experience, but none is for sale in the arena.
                (alive, died && self.next != Next::Arena)
            }
            Step::Heal(who) => {
                let alive = self.is_alive(who);
                let one = self.people[who];
                let is_down = |world: &World| {
                    let one = world.character(one);
                    one.is_some_and(|one| one.life().hit_points() < 1)
                };
                // Also for the dead, for whom it must do nothing.
                self.world.heal(one, CURE, HEALTHY);
                while alive && is_down(&self.world) {
                    self.world.heal(one, CURE, HEALTHY);
                }
                (alive, false)
            }
            Step::End(who) => {
                let alive = self.is_alive(who);
                let death = self.world.kill(self.people[who]);
                self.dies(who, death);
                (alive, false)
            }
            Step::Leave(who) => {
                let one = self.people[who];
                let has = |place| self.world.items_in(place).next().is_some();
                let wears = Slot::ALL.iter().any(|slot| has(Place::Worn(one, *slot)));
                if has(Place::Carried(one)) || wears {
                    return (false, false);
                }
                (self.world.remove_character(one).is_some(), false)
            }
            Step::Bury(who) => {
                let death = self.deaths.remove(&who);
                (death.map(|death| self.bury(who, death)).is_some(), false)
            }
            Step::Wake(who) => {
                let death = self.deaths.remove(&who);
                (death.map(|death| self.world.revive(death)).is_some(), false)
            }
        }
    }

    /// The same hour: those whom the server gave something gain that, and nothing helps the others.
    pub fn hour(&mut self, most: i32, gains: &[Option<i32>]) {
        for (who, gain) in self.people.iter().zip(gains) {
            let helped = self.world.recover(*who, gain.unwrap_or(1), most);
            assert_eq!(helped, gain.is_some(), "an hour for {who:?}");
        }
        assert_eq!(self.world.check(), Vec::<String>::new());
    }

    /// One cure: see [`Cpp::cure`].
    pub fn cure(&mut self, who: Who, most: i32) {
        self.world.heal(self.people[who], CURE, most);
    }

    /// Whether they sit, sleep, fight or stand now, as they want to. If not, they stay as they are.
    pub fn takes(&mut self, who: Who, position: Position) -> bool {
        self.world.take_position(self.people[who], position)
    }

    /// The position in which others see them.
    pub fn position(&self, who: Who) -> Option<Position> {
        let one = self.world.character(self.people[who])?;
        one.life().position().known()
    }

    fn come(&mut self, new: Comes) {
        let monster = self.world.new_monster(MONSTER, &mut Lowest).unwrap();
        let (body, _) = self.world.remove_character(monster).unwrap();
        let healthy = Newcomer {
            life: Life::new(HEALTHY, Coded::from_number(new.position), 0, 1),
            ..body.into()
        };
        let who = self.world.enter_player(healthy);
        if new.paralysed {
            let effects = self.world.effects_mut(who);
            effects.expect("they came just now").set(Flags {
                affected: AffectFlags::PARALYSIS,
                ..Flags::default()
            });
        }
        self.world.enter(who, self.room).unwrap();
        self.people.push(who);
    }

    fn is_alive(&self, who: Who) -> bool {
        let one = self.world.character(self.people[who]);
        one.is_some_and(|one| !one.life().is_dead())
    }

    fn dies(&mut self, who: Who, death: Option<Death>) {
        let Some(death) = death else {
            return;
        };
        match self.next {
            Next::Later => {
                let other = self.deaths.insert(who, death);
                assert_eq!(other, None, "{who} died twice");
            }
            Next::Corpse => self.bury(who, death),
            Next::Arena => self.world.revive(death),
        }
    }

    fn bury(&mut self, who: Who, death: Death) {
        let corpse = Item::new(ItemNumber::NONE);
        let buried = self.world.bury(death, corpse).expect("they are there");
        let at = self.world.place(buried.corpse);
        assert_eq!(at, Some(Place::Room(self.room)));
        self.corpses.push((who, buried.corpse));
    }

    pub fn seen(&self) -> Seen {
        let body = |one: &CharacterId| {
            let life = self.world.character(*one)?.life();
            let position = life.position().number();
            Some(Body::new(life.hit_points().into(), position.into()))
        };
        let whose = |thing: &ItemId| match self.world.place(*thing)? {
            Place::Carried(one) | Place::Worn(one, _) => {
                let who = self.people.iter().position(|other| *other == one)?;
                Some(Whose::With(who))
            }
            Place::Inside(corpse) => {
                let (who, _) = self.corpses.iter().find(|(_, other)| *other == corpse)?;
                Some(Whose::InCorpseOf(*who))
            }
            Place::Room(_) => None,
        };
        let corpse = |(who, corpse): &(Who, ItemId)| {
            let ours = |item| self.things.iter().position(|thing| *thing == item);
            let inside = self.world.items_in(Place::Inside(*corpse));
            (*who, inside.filter_map(ours).collect())
        };
        Seen {
            people: self.people.iter().map(body).collect(),
            corpses: self.corpses.iter().map(corpse).collect(),
            things: self.things.iter().map(whose).collect(),
        }
    }
}
