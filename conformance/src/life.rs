//! Who lives, who has died and what is in their corpse, in the C++ server (`drive/combat.c`) and in
//! the `World` of `game`: some people, to whom one step after the other happens.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use game::class::{Class, Levels};
use game::effects::{Effects, numbers::Numbers};
use game::skills::Skill;
use game::world::code::Coded;
use game::world::flags::AffectFlags;
use game::world::live::player::Rank;
use game::world::live::{
    Causes, CharacterId, Item, ItemId, Life, Newcomer, OwnFlags, Place, Player, RoomId, Settled,
    Slot, Things, World,
};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::template::Definitions;
use rules::position::Position;

use crate::combat::number::{ACT_ISNPC, AFF_PARALYSIS, ITEM_TRASH, TYPE_HIT};
use crate::combat::{Answer, Server};
use crate::places::{Lowest, set_flags};
use crate::session::login;
use crate::world::{NOW, small};

/// Whoever goes has nothing in the server then: see `Step::Leave`.
const WITH_ALL: Things = Things::Go;

/// Somebody or something, by the order in which they came.
pub type Who = usize;
pub type What = usize;

/// The hit points that everybody has at first, and at most.
pub const HEALTHY: i32 = 5;
/// What `spell_cure_light` gives back at least.
const CURE: i32 = 2;
/// What a kill is worth, for everybody who comes.
pub const WORTH: i64 = 22;

/// In which somebody comes. Files have monsters in all of these: "An aunt" lies there mortally
/// wounded with 4,300 hit points, and the last of them is no position.
pub const POSITIONS: [i8; 7] = [STANDING.position, 1, 2, 3, 5, 9, 10];

/// A kind of monster for each of the positions, in their order.
fn kinds() -> &'static Definitions {
    static KINDS: OnceLock<Definitions> = OnceLock::new();
    KINDS.get_or_init(|| {
        let kind = |(place, position)| {
            let number = place + 1;
            format!(
                "#{number}\nbody~\na body~\nA body.\n~\n~\n0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n\
                 {position} 8 0\n"
            )
        };
        let kinds: String = POSITIONS.iter().enumerate().map(kind).collect();
        small(&kinds)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Come(Comes),
    /// They get something new, in their hands or in this slot.
    Give(Who, Option<usize>),
    Hurt(Who, i32),
    /// One cure, and more until they have hit points.
    Heal(Who),
    /// Something stuns them, and paralyses nobody.
    Stun(Who),
    /// They die, and not of a blow.
    End(Who),
    Leave(Who),
    /// Somebody sees to a death: with a corpse, or they wake.
    Bury(Who),
    Wake(Who),
    /// Before that, they take themselves out of the game.
    Vanish(Who),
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
    /// The experience of whoever killed all those who died of a wound.
    pub killer: i64,
    /// None is gone.
    pub people: Vec<Option<Body>>,
    /// Each corpse that there is, with what is in it, first to last.
    pub corpses: Vec<(Who, Vec<What>)>,
    /// None is a place where nothing should be.
    pub things: Vec<Option<Whose>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub experience: i64,
    pub hit_points: i64,
    /// Its number, with that of standing for all above it that wounds do not decide: whether they
    /// fight is not in `World` yet.
    pub position: i64,
}

impl Body {
    fn new(experience: i64, hit_points: i64, position: i64) -> Body {
        let number = |position: Position| i64::from(Coded::from(position).number());
        let is_down = position <= number(Position::Stunned);
        Body {
            experience,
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

/// What puts somebody into another position without a wound.
#[derive(Clone, Copy, Debug)]
pub enum Means {
    /// The spell. Who has hit points lies stunned.
    Paralysis,
    /// Who has hit points sits, and is paralysed.
    Bash,
    /// Off a mount. Who has hit points sits.
    Fall,
    /// Somebody else turns them on themselves. Who has hit points fights.
    Attack,
    /// They run, and find no way out. Who has hit points gets to their feet.
    Fear,
}

/// Of a warrior, and high enough to learn from all who come.
const KILLER_LEVEL: u8 = 40;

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
        let warrior = Class::Warrior as usize;
        server.set(format_args!("be {KILLER} level_{warrior} {KILLER_LEVEL}"));
        server.set(format_args!("be {KILLER} experience 0"));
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
                self.server.set(format_args!("be {who} experience {WORTH}"));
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
            Step::Stun(who) => {
                // Whoever fights and lies stunned stands up with the next blow, as that ends their
                // fight. That is for the fight, which is not in `World` yet.
                self.now = self.server.does(format_args!("stop {}", who + 1));
                format!("stun {}", who + 1)
            }
            Step::End(who) => format!("die {}", who + 1),
            Step::Leave(who) => format!("leave {}", who + 1),
            Step::Bury(_) | Step::Wake(_) | Step::Vanish(_) => return Outcome::Refused,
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

    /// The one who strikes does this to somebody, who does not save themselves.
    pub fn bring_to(&mut self, who: usize, by: Means) {
        let who = who + 1;
        // The first draw is for the saving throw, and the second is above the 25 at which a bash
        // fails anyway.
        self.server
            .set(format_args!("choices 0 99{}", " 0".repeat(100)));
        let request = match by {
            Means::Paralysis => format!("paralyze {KILLER} {who}"),
            Means::Bash => {
                let bash = Skill::Bash.number();
                self.server
                    .set(format_args!("be {KILLER} skill_{bash} 100"));
                self.server.set(format_args!("be {KILLER} move 1000"));
                format!("bash {KILLER} {who}")
            }
            Means::Fall => {
                self.server.set(format_args!("mount {who} {KILLER}"));
                format!("unseat {who}")
            }
            // Whoever was hurt fights already.
            Means::Attack => {
                self.now = self.server.does(format_args!("stop {who}"));
                format!("start {who} {KILLER}")
            }
            Means::Fear => {
                self.now = self.server.does(format_args!("stop {who}"));
                format!("run {who}")
            }
        };
        self.now = self.server.does(request);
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

    /// The position in which others see them.
    pub fn position(&self, who: usize) -> Option<Position> {
        let one = self.now.seen.characters[who + 1].as_ref()?;
        Coded::from_number(one.position.try_into().ok()?).known()
    }

    pub fn seen(&self) -> Seen {
        let seen = &self.now.seen;
        let bodies = seen.characters.iter().skip(1);
        let bodies = bodies.map(|body| body.as_ref());
        let bodies =
            bodies.map(|one| one.map(|one| Body::new(one.experience, one.hit, one.position)));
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
            killer: seen.body(KILLER).experience,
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
    killer: CharacterId,
    people: Vec<CharacterId>,
    things: Vec<ItemId>,
    corpses: Vec<(Who, ItemId)>,
    /// Those that nobody has seen to yet.
    deaths: BTreeMap<Who, Settled>,
}

impl Rust {
    pub fn new(next: Next) -> Rust {
        let mut world = World::new(kinds().clone());
        let room = world.find_room(RoomNumber(1)).expect("a room");
        let killer = player(&mut world, 0, Levels::one(Class::Warrior, KILLER_LEVEL));
        let _ = world.enter(killer, room).unwrap();
        Rust {
            room,
            world,
            next,
            killer,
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
        Outcome::Done { paid }
    }

    /// Whether it was for them, and how often somebody gets experience.
    fn tries(&mut self, step: Step) -> (bool, usize) {
        match step {
            Step::Come(new) => {
                self.come(new);
                (true, 0)
            }
            Step::Give(who, slot) => {
                if !self.is_alive(who) {
                    return (false, 0);
                }
                let thing = Item::new(ItemNumber::NONE);
                let one = self.people[who];
                let place = slot.map_or(Place::Carried(one), |slot| {
                    Place::Worn(one, Slot::from_number(slot).expect("a slot"))
                });
                let thing = self.world.add_item(thing, place);
                self.things.push(thing.expect("a free place"));
                (true, 0)
            }
            Step::Hurt(who, by) => {
                let alive = self.is_alive(who);
                let Some(death) = self.world.hurt(self.people[who], by) else {
                    return (alive, 0);
                };
                if self.next == Next::Arena {
                    self.dies(who, death.unrewarded());
                    return (alive, 0);
                }
                let (death, rewards) = self.world.reward(death, self.killer);
                self.dies(who, death);
                let learned = rewards.iter().filter_map(|reward| reward.learned);
                (alive, learned.filter(|learned| learned.gained > 0).count())
            }
            Step::Heal(who) => {
                let alive = self.is_alive(who);
                let one = self.people[who];
                // Also for the dead, for whom it must do nothing.
                self.world.heal(one, CURE, HEALTHY);
                while alive && self.is_down(who) {
                    self.world.heal(one, CURE, HEALTHY);
                }
                (alive, 0)
            }
            Step::Stun(who) => {
                let alive = self.is_alive(who);
                let was_up = alive && !self.is_down(who);
                assert_eq!(self.world.stun(self.people[who]), was_up, "stuns {who}");
                (alive, 0)
            }
            Step::End(who) => {
                let alive = self.is_alive(who);
                if let Some(death) = self.world.kill(self.people[who]) {
                    self.dies(who, death.unrewarded());
                }
                (alive, 0)
            }
            Step::Leave(who) => {
                if self.has_something(who) {
                    return (false, 0);
                }
                let gone = self.world.extract_character(self.people[who], WITH_ALL);
                (gone.is_ok(), 0)
            }
            Step::Bury(who) => {
                let death = self.deaths.remove(&who);
                (death.map(|death| self.bury(who, death)).is_some(), 0)
            }
            Step::Wake(who) => {
                let death = self.deaths.remove(&who);
                (death.map(|death| self.world.revive(death)).is_some(), 0)
            }
            Step::Vanish(who) => {
                if self.has_something(who) {
                    return (false, 0);
                }
                let Some(death) = self.deaths.remove(&who) else {
                    return (false, 0);
                };
                let vanished = self.world.vanish(&death, WITH_ALL);
                assert!(vanished.is_ok(), "a monster can do this");
                let corpse = Item::new(ItemNumber::NONE);
                let buried = self.world.bury(death, corpse, &mut Lowest);
                assert!(buried.is_none(), "nobody is there to bury");
                (true, 0)
            }
        }
    }

    /// They lie stunned, sit, fight or stand, if their wounds have not put them lower.
    pub fn bring_to(&mut self, who: Who, by: Means) {
        let is_down = self.is_down(who);
        let who = self.people[who];
        match by {
            Means::Paralysis | Means::Bash => {
                set_flags(&mut self.world, who, AffectFlags::PARALYSIS);
            }
            Means::Fall | Means::Attack | Means::Fear => (),
        }
        match by {
            Means::Paralysis => {
                self.world.stun(who);
            }
            Means::Bash | Means::Fall => {
                self.world.take_position(who, Position::Sitting);
            }
            Means::Attack => {
                let begins = self.world.start_fight(who, self.killer);
                assert_eq!(begins.is_err(), is_down, "{who:?}");
            }
            Means::Fear => self.world.get_up(who),
        }
    }

    /// They have no hit points.
    fn is_down(&self, who: Who) -> bool {
        let one = self.world.character(self.people[who]);
        one.is_some_and(|one| one.life().hit_points() < 1)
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
        let kind = POSITIONS.iter().position(|it| *it == new.position);
        let kind = MonsterNumber(kind.expect("a kind for each position") as i32 + 1);
        let monster = self.world.new_monster(kind, NOW, &mut Lowest).unwrap();
        let life = *self.world.character(monster).unwrap().life();
        assert_eq!((life.hit_points(), life.experience()), (HEALTHY, WORTH));
        let who = if self.next == Next::Arena {
            let gone = self.world.extract_character(monster, WITH_ALL);
            let (body, left) = gone.expect("they have just come");
            let body = body.with(left.money);
            self.world
                .enter_player(login("Somebody"), body, Player::default())
        } else {
            monster
        };
        if new.paralysed {
            set_flags(&mut self.world, who, AffectFlags::PARALYSIS);
        }
        let _ = self.world.enter(who, self.room).unwrap();
        self.people.push(who);
    }

    fn has_something(&self, who: Who) -> bool {
        !self.world.belongings(self.people[who]).is_empty()
    }

    fn is_alive(&self, who: Who) -> bool {
        let one = self.world.character(self.people[who]);
        one.is_some_and(|one| !one.life().is_dead())
    }

    fn dies(&mut self, who: Who, death: Settled) {
        match self.next {
            Next::Later => {
                let other = self.deaths.insert(who, death);
                assert_eq!(other, None, "{who} died twice");
            }
            Next::Corpse => self.bury(who, death),
            Next::Arena => self.world.revive(death),
        }
    }

    fn bury(&mut self, who: Who, death: Settled) {
        let corpse = Item::new(ItemNumber::NONE);
        let buried = self.world.bury(death, corpse, &mut Lowest);
        let buried = buried.expect("they are there");
        let corpse = buried.corpse.expect("they died in a room");
        let at = self.world.place(corpse);
        assert_eq!(at, Some(Place::Room(self.room)));
        self.corpses.push((who, corpse));
    }

    pub fn seen(&self) -> Seen {
        let body = |one: &CharacterId| {
            let life = self.world.character(*one)?.life();
            let position = life.position().number();
            let hit_points = life.hit_points().into();
            Some(Body::new(life.experience(), hit_points, position.into()))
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
        let killer = self
            .world
            .character(self.killer)
            .expect("nothing hurts them");
        Seen {
            killer: killer.life().experience(),
            people: self.people.iter().map(body).collect(),
            corpses: self.corpses.iter().map(corpse).collect(),
            things: self.things.iter().map(whose).collect(),
        }
    }
}

/// Somebody who plays, with the body of a monster.
pub fn player(world: &mut World, experience: i64, levels: Levels) -> CharacterId {
    let body = MonsterNumber(1);
    with_record(world, body, experience, levels, Player::default())
}

/// One of the gods, who plays as well.
pub fn god(world: &mut World, experience: i64, levels: Levels) -> CharacterId {
    let rank = Rank {
        trust: 1,
        ..Rank::default()
    };
    let god = Player {
        rank,
        ..Player::default()
    };
    with_record(world, MonsterNumber(1), experience, levels, god)
}

/// Somebody who plays, with this body and this record.
pub fn with_record(
    world: &mut World,
    body: MonsterNumber,
    experience: i64,
    levels: Levels,
    player: Player,
) -> CharacterId {
    let body = with_body(world, body, experience, levels);
    world.enter_player(login("Somebody"), body, player)
}

/// Somebody with the body of such a monster, before they are in the game.
pub fn with_body(
    world: &mut World,
    body: MonsterNumber,
    experience: i64,
    levels: Levels,
) -> Newcomer {
    let body = world.new_monster(body, NOW, &mut Lowest).unwrap();
    let (body, left) = world.extract_character(body, WITH_ALL).unwrap();
    let standing = Coded::from(Position::Standing);
    Newcomer {
        life: Life::new(HEALTHY, standing, experience, levels),
        ..body.with(left.money)
    }
}

/// Of this sex, whatever number it is, as a file can have it. Nothing changes them.
pub fn of_sex(body: Newcomer, sex: i8) -> Newcomer {
    let own = Numbers {
        sex,
        ..*body.causes.own()
    };
    Newcomer {
        causes: Causes::new(own, OwnFlags::OfRace, Effects::default()),
        ..body
    }
}
