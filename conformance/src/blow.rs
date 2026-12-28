//! A blow, and all that comes of it, in the C++ server (`drive/combat.c`) and with `game::fight`:
//! who is around, what they have, and what happens, from both ends.
//!
//! The people of a test are made in a [`World`] first. The server gets the numbers that they have
//! there, with all that is added to them. What the rest of the game would do is told as the driver
//! tells it. A death that nobody gets anything for is a step of its own: [`Step::Dies`].

mod death;
mod killed;

use std::collections::BTreeMap;
use std::fmt::Write;

use game::channels::log::LogLine;
use game::class::{Class, Levels};
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Form, Hands, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::fight::{self, Besides, Blow, Fate, FeelsAura, Flees, Means, Missile, Most, Strikes};
use game::monsters::prey::Prey;
use game::program::{Owner, Value};
use game::pulse::Tick;
use game::random::{Chances, Random};
use game::sight::View;
use game::skills::Skill;
use game::slot::Slot;
use game::spells::working::{Goal, Working};
use game::spells::{LetsOut, Unleashed};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::{ItemKind, Sector};
use game::world::flags::{
    AffectFlags, DoorFlags, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::live::player::Home;
use game::world::live::{
    Causes, Charm, Conditions, Duels, Feeling, Life, Money, OwnFlags, Player, Unbound,
};
use game::world::live::{CharacterId, Gone, Here, Item, ItemId, Place, RoomId, Things, World};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{self, Exit, Immunity};
use game::zones::Sweeps;
use rules::position::Position;

use crate::arrivals::login;
use crate::combat::{Answer, Event, Server};
use crate::land::strike;
use crate::places::{Lowest, blank, seat};
use crate::waits::Waits;
use crate::world::{FIELD, FIRST_ROOM, MORGUE, NOW, body, room_number, small_with};

pub use death::{Estate, Lying, Verdict, plays_deaths};

/// The first who came is 0.
pub type Who = usize;

/// The rooms in which somebody can be, with their numbers in the driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Where everybody comes to who has no other home.
    Temple,
    Here,
    Near,
    /// To which corpses are taken. Nothing leads there.
    Morgue = (MORGUE - FIRST_ROOM) as isize,
    /// An arena in which nobody goes back to their own body to die. Nothing leads there.
    Field,
}

/// All rooms from the temple to the field.
const ROOMS: usize = Where::Field as usize + 1;

impl Where {
    fn room(self) -> RoomNumber {
        numbered(self as usize)
    }
}

/// What becomes of somebody who flees, or who gets the spell of a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flight {
    /// They find no way.
    #[default]
    Stays,
    /// They run into something, and leave the game.
    Leaves,
    /// Whoever they fight leaves it.
    OtherLeaves,
    Gets(Where),
}

impl Flight {
    /// Of the driver.
    fn number(self) -> i64 {
        match self {
            Flight::Stays => 0,
            Flight::Leaves => 1,
            Flight::OtherLeaves => 2,
            Flight::Gets(room) => 3 + room as i64,
        }
    }
}

/// What only a player has.
#[derive(Clone, Debug)]
pub struct Played {
    pub is_god: bool,
    pub flags: PlayerFlags,
    /// The hit points at which they flee. 0 leaves it to the game.
    pub wimpy: i16,
    /// 0 for none.
    pub home: i32,
    /// In percent.
    pub learned: Vec<(Skill, u8)>,
}

/// What somebody is to whom they follow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bond {
    #[default]
    Follows,
    /// Both are in one group.
    Grouped,
    Charmed,
}

/// What of somebody is only asked in a round.
#[derive(Clone, Debug, Default)]
pub struct Habits {
    /// So many blows a monster has.
    pub attacks: i16,
    /// So many more they have in their next turn.
    pub more_blows: i16,
    /// So many pulses they have to wait at first, or whoever answers for them.
    pub held_back: u32,
    /// What comes of each thing that they do besides, in the order of [`Besides`]. Then of a program for
    /// whom they kill, and of two for their own death, in the order of [`fight::Moment`]. In those the
    /// other one is the one of the two who is not theirs.
    pub does: [Flight; 8],
    /// Where they come to who charge, if the way is clear.
    pub rushes_to: Option<Where>,
    /// On that way they fall asleep.
    pub dozes: bool,
}

#[derive(Clone, Debug)]
pub struct Person {
    /// None is a monster.
    pub played: Option<Played>,
    pub at: Where,
    pub warrior: u8,
    /// For players only.
    pub thief: u8,
    pub others: Vec<(Class, u8)>,
    pub race: i16,
    pub flags: MonsterFlags,
    pub hit_points: i32,
    pub most_hit_points: i32,
    /// Either can be less than nothing: some skills do not ask for what they take.
    pub mana: i16,
    pub movement: i16,
    pub position: Position,
    pub strength: Strength,
    pub dexterity: i8,
    /// In tens.
    pub armor: i16,
    /// From 0 to 40.
    pub hit_bonus: i16,
    pub damage_bonus: i16,
    pub dice: i8,
    pub sides: i8,
    /// What a shifter has made of them.
    pub bare_hands: Option<Hands>,
    /// What they are under at first. A monster has it from its file, but for the second word of the
    /// flags. Everything else is of no effect and of no race: once it is taken away, it is gone.
    pub own: Flags,
    pub under: Vec<(Skill, Change)>,
    /// Those with lower numbers.
    pub follows: Option<Who>,
    pub bond: Bond,
    /// See [`Setting::mount_of`].
    pub rides: Option<Who>,
    pub flight: Flight,
    pub habits: Habits,
    pub estate: Estate,
    /// A monster whose body a player has at the beginning, with all that is theirs. They are in no
    /// company, and do nothing in their own body.
    pub shape_of: Option<Who>,
}

/// Something that somebody has on.
#[derive(Clone, Debug)]
pub struct Thing {
    pub by: Who,
    pub on: Slot,
    pub kind: ItemKind,
    pub values: [i32; 4],
    pub weight: i32,
    pub flags: ItemFlags,
    /// Nobody who kills them gets it.
    pub is_kept: bool,
    /// Its program lays it on the floor when somebody takes it off. The driver runs none for a missile
    /// that comes off with a bow.
    pub falls: bool,
    /// What it costs to keep it. With less than 0 nobody can.
    pub rent: i32,
    pub effects: Vec<template::Effect>,
    /// They have it with them, and put it on when all else is said. Then a weapon makes a monster as
    /// strong as it needs in both, and not only here.
    pub comes_last: bool,
}

#[derive(Clone, Debug)]
pub struct Setting {
    pub flags: RoomFlags,
    pub sector: Sector,
    /// The ways out of here.
    pub exits: Vec<(Direction, Where, DoorFlags)>,
    /// The same ways lead back, so that one can see through.
    pub lead_back: bool,
    /// Whoever is murdered lives on.
    pub is_free_for_all: bool,
    pub is_chaos_night: bool,
    pub people: Vec<Person>,
    pub things: Vec<Thing>,
}

impl Setting {
    /// Whom somebody rides at the beginning. Nobody rides who is not where their mount is.
    pub fn mount_of(&self, who: Who) -> Option<Who> {
        let rider = &self.people[who];
        let is_with = |mount: &Who| self.people[*mount].at == rider.at;
        rider.rides.filter(is_with)
    }
}

/// What whoever explodes is hurt by.
const SHARDS: Means = Means::Skill(Skill::Explode);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Begins(Who, Who),
    /// The palm reader gives the evil eye to the opponent.
    Eye(Who, Who),
    Stops(Who),
    Strikes(Blow, Who, Who),
    /// By whom, whom, how much and with what.
    Hurts(Who, Who, i32, Means),
    Shoots(Who, Who, i32, Means),
    /// They explode, and it hurts themselves so much.
    Explodes(Who, i32),
    /// One of the things of the setting, which is somebody's, comes to where somebody else is.
    Throws {
        by: Who,
        whom: Who,
        thing: usize,
        way: Direction,
        /// Through so many exits.
        rooms: i32,
    },
    /// Somebody holds whom they fight.
    Holds(Who),
    Hates(Who, Who),
    Charges(Who, Who),
    Round,
    /// Poison runs through all who have it, at this pulse of the hour: `drain_life_pulse`.
    Poison(u64),
    /// Somebody has just died, with so many hit points, and nobody gets anything for it.
    Dies {
        who: Who,
        hit_points: i32,
        /// Another player has done it.
        is_murdered: bool,
    },
    /// The room kills somebody: `do_death_trap`.
    IsTrapped(Who),
}

impl Step {
    /// The same by and to others.
    #[must_use]
    pub fn with(self, other: impl Fn(Who) -> Who) -> Step {
        match self {
            Step::Begins(who, whom) => Step::Begins(other(who), other(whom)),
            Step::Eye(reader, who) => Step::Eye(other(reader), other(who)),
            Step::Stops(who) => Step::Stops(other(who)),
            Step::Strikes(blow, who, whom) => Step::Strikes(blow, other(who), other(whom)),
            Step::Hurts(by, who, points, with) => Step::Hurts(other(by), other(who), points, with),
            Step::Shoots(by, who, points, with) => {
                Step::Shoots(other(by), other(who), points, with)
            }
            Step::Explodes(who, points) => Step::Explodes(other(who), points),
            Step::Throws {
                by,
                whom,
                thing,
                way,
                rooms,
            } => Step::Throws {
                by: other(by),
                whom: other(whom),
                thing,
                way,
                rooms,
            },
            Step::Holds(who) => Step::Holds(other(who)),
            Step::Hates(who, whom) => Step::Hates(other(who), other(whom)),
            Step::Charges(who, whom) => Step::Charges(other(who), other(whom)),
            Step::Round => Step::Round,
            Step::Poison(pulse) => Step::Poison(pulse),
            Step::IsTrapped(who) => Step::IsTrapped(other(who)),
            Step::Dies {
                who,
                hit_points,
                is_murdered,
            } => Step::Dies {
                who: other(who),
                hit_points,
                is_murdered,
            },
        }
    }
}

/// How a monster picks somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Prey(Prey),
    Attacker,
}

impl Pick {
    pub const ALL: [Pick; 3] = [
        Pick::Prey(Prey::Players),
        Pick::Prey(Prey::OtherRaces),
        Pick::Attacker,
    ];

    /// Whether anybody asks how this one picks: only whoever attacks by itself does so.
    pub fn is_for(self, one: &Person) -> bool {
        let attacks = |flag| one.played.is_none() && one.flags.has(flag);
        match self {
            Pick::Prey(Prey::Players) => attacks(MonsterFlags::AGGRESSIVE),
            Pick::Prey(Prey::OtherRaces) => attacks(MonsterFlags::META_AGG),
            Pick::Attacker => true,
        }
    }
}

/// Somebody who is still in the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub room: usize,
    pub position: i64,
    pub hit_points: i64,
    pub mana: i64,
    pub movement: i64,
    pub fights: Option<Who>,
    pub leader: Option<Who>,
    pub mount: Option<Who>,
    pub attacked_first: bool,
    /// Those of a spell, a thing or themselves.
    pub affected: [i64; 2],
    pub spells: Vec<i64>,
    pub waits: i64,
    pub hates: Vec<Who>,
    pub holds: Option<Who>,
    pub more_blows: i64,
    /// They leave their zone. In a round they only begin to if they begin to hunt.
    pub roams: bool,
    /// By their numbers in the driver.
    pub worn: Vec<usize>,
    /// So many things they carry.
    pub carries: usize,
    pub gold: [i64; 2],
    pub experience: i64,
    pub alignment: i64,
    pub conditions: Vec<i64>,
    /// What they have for players whom they have killed, and how often one has killed them.
    pub kills: [i64; 2],
    /// Whether they have done something to other players for which there is a flag.
    pub deeds: PlayerFlags,
}

impl Body {
    /// Whoever has another shape is not here in their own body, and what it has counts only when they
    /// are back.
    fn waiting() -> Body {
        Body {
            room: usize::MAX,
            ..Body::default()
        }
    }
}

/// The flags of players who have done something to others.
const DEEDS: [PlayerFlags; 3] = [PlayerFlags::PKILLER, PlayerFlags::LOSER, PlayerFlags::THIEF];

fn deeds(flags: PlayerFlags) -> PlayerFlags {
    let has = DEEDS.into_iter().filter(|flag| flags.has(*flag));
    has.fold(PlayerFlags(0), PlayerFlags::with)
}

/// What came of a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Came {
    /// Draws, what each has read between two of them, and what other parts do.
    pub events: Vec<Event>,
    pub then: Then,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Then {
    /// Whether whoever was struck is dead or gone, if anybody asks.
    pub is_over: Option<bool>,
    pub log: Vec<String>,
    /// None for who is gone.
    pub people: Vec<Option<Body>>,
    /// All who fight. Whoever began last is first.
    pub list: Vec<Who>,
    /// All who charge, in the same order.
    pub charging: Vec<Who>,
    /// By room.
    pub lies: Vec<(usize, Vec<Lying>)>,
}

// ---- Ours ----

/// The numbers of the driver: some that a test chooses, and then those of a generator.
struct Drawn {
    choices: Vec<u32>,
    chosen: usize,
    more: u32,
    events: Vec<Event>,
}

impl Drawn {
    fn choose(&mut self, size: u32) -> i32 {
        let choice = self.choices.get(self.chosen).copied();
        let choice = if let Some(choice) = choice {
            self.chosen += 1;
            choice
        } else {
            self.more = self.more.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            self.more >> 8
        };
        (choice % size) as i32
    }

    fn drew(&mut self, how: &str, bounds: [i32; 2], came: i32) -> i32 {
        let event = Event::Drew(how.to_owned(), bounds.map(i64::from), came.into());
        self.events.push(event);
        came
    }
}

impl Random for Drawn {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        let span = to - from + 1;
        if span == 0 {
            return from;
        }
        let came = from + self.choose(span.unsigned_abs());
        self.drew("number", [from, to], came)
    }

    fn dice(&mut self, count: i32, sides: i32) -> i32 {
        if sides <= 0 || count <= 0 {
            return 0;
        }
        let came = count + self.choose((count * (sides - 1) + 1).unsigned_abs());
        self.drew("dice", [count, sides], came)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        if to <= from {
            return from;
        }
        let came = from + self.choose((to - from + 1).unsigned_abs());
        self.drew("range", [from, to], came)
    }

    fn percent(&mut self) -> i32 {
        let came = 1 + self.choose(100);
        self.drew("percent", [1, 100], came)
    }
}

/// The setting in a [`World`], and what `game::fight` asks of the rest of the game.
pub struct Ours<'a> {
    setting: &'a Setting,
    world: World,
    ids: Vec<CharacterId>,
    items: Vec<ItemId>,
    most: Vec<Most>,
    waits: Waits,
    log: Vec<String>,
    random: Drawn,
    /// The last zone that had to wake before somebody came.
    woken: Option<ZoneNumber>,
}

/// Behind all that are of the setting.
const PATTERN: MonsterNumber = MonsterNumber(1000);

/// A race that gives no flags.
pub const HUMAN: i16 = 0;

/// Each kind of monster, as its file has it.
fn kinds(setting: &Setting) -> String {
    let mut all = String::new();
    for (who, is) in setting.people.iter().enumerate() {
        if is.played.is_some() {
            continue;
        }
        let Immunity {
            resistant,
            immune,
            susceptible,
        } = is.own.immunity;
        let name = format!("Body{who}~\n");
        write!(all, "#{}\n{}~\n{name}{name}~\n", who + 1, known_as(who)).unwrap();
        let (flags, affected) = (is.flags.0, is.own.affected.0);
        let (alignment, attacks) = (is.estate.alignment, is.habits.attacks);
        writeln!(all, "{flags} {affected} {alignment} A {attacks}").unwrap();
        let (hits, armor, hit_points) = (20 - is.hit_bonus, is.armor, is.most_hit_points);
        write!(all, "{} {hits} {armor} {hit_points} ", is.warrior).unwrap();
        writeln!(all, "{}d{}{:+}", is.dice, is.sides, is.damage_bonus).unwrap();
        let (resistant, immune, susceptible) = (resistant.0, immune.0, susceptible.0);
        writeln!(
            all,
            "-1 {} {} {}\n8 8 3 {resistant} {immune} {susceptible}",
            is.estate.gold, is.estate.experience, is.race
        )
        .unwrap();
    }
    all += &body(PATTERN.0.unsigned_abs());
    all
}

impl Person {
    fn numbers(&self) -> Numbers {
        Numbers {
            strength: self.strength,
            dexterity: self.dexterity,
            most_hit_points: self.most_hit_points,
            armor: self.armor * 10,
            hit_bonus: self.hit_bonus,
            damage_bonus: self.damage_bonus,
            dice: self.dice,
            sides: self.sides,
            weight: self.estate.weight.into(),
            ..Numbers::default()
        }
    }

    fn levels(&self) -> Levels {
        let mut levels = Levels::one(Class::Warrior, self.warrior);
        for (class, level) in [(Class::Thief, self.thief)].iter().chain(&self.others) {
            if *level > 0 {
                levels.0[*class as usize] = *level;
            }
        }
        levels
    }
}

fn player(played: &Played, levels: Levels) -> Player {
    let mut player = Player::default();
    let classes = Class::ALL.iter().filter(|class| levels.of(**class) > 0);
    player.learned.classes = classes.fold(0, |all, class| all | 1 << *class as u32);
    player.home = Home::new(played.home, 0);
    player.rank.trust = played.is_god.into();
    player.settings.flags = played.flags;
    player.settings.wimpy = played.wimpy;
    let learned = |skill: usize| {
        let learned = played.learned.iter();
        let learned = learned.filter(|(which, _)| usize::from(which.number()) == skill);
        let learned = learned
            .map(|(_, learned)| *learned)
            .next_back()
            .unwrap_or(0);
        game::save::Skill {
            learned,
            ..Default::default()
        }
    };
    player.learned.skills = (0..game::save::Skills::MOST).map(learned).collect();
    player
}

impl<'a> Ours<'a> {
    pub fn new(setting: &'a Setting) -> Ours<'a> {
        let mut world = World::new(small_with(&kinds(setting), death::kinds()));
        if setting.is_free_for_all {
            world.allow_duels(Duels::Everybody);
        }
        world.set_chaos(setting.is_chaos_night);
        // As the driver calls them.
        for number in 0..ROOMS {
            let room = world.find_room(numbered(number)).unwrap();
            let name = format!("Room {number}");
            world.room_mut(room).unwrap().name = name.as_str().into();
        }
        let field = world.find_room(Where::Field.room()).unwrap();
        world.room_mut(field).unwrap().flags = RoomFlags::ARENA;
        let here = world.find_room(Where::Here.room()).unwrap();
        let here = world.room_mut(here).unwrap();
        here.sector = setting.sector.into();
        here.flags = setting.flags;
        for (way, to, flags) in &setting.exits {
            here.exits[*way] = Some(Exit {
                description: Default::default(),
                keyword: Default::default(),
                flags: *flags,
                key: ItemNumber::NONE,
                to: to.room(),
            });
        }
        let back = setting.exits.iter().filter(|_| setting.lead_back);
        for (way, from, flags) in back {
            let from = world.find_room(from.room()).unwrap();
            world.room_mut(from).unwrap().exits[way.opposite()] = Some(Exit {
                description: Default::default(),
                keyword: Default::default(),
                flags: *flags,
                key: ItemNumber::NONE,
                to: Where::Here.room(),
            });
        }

        // What nobody asks about.
        let pattern = world.new_monster(PATTERN, NOW, &mut Lowest).unwrap();
        let (pattern, left) = world.extract_character(pattern, Things::Go).unwrap();
        let pattern = pattern.with(left.money);
        let mut ids = Vec::new();
        for (who, person) in setting.people.iter().enumerate() {
            let id = match &person.played {
                None => {
                    let kind = MonsterNumber(i32::try_from(who + 1).unwrap());
                    world.new_monster(kind, NOW, &mut Lowest).unwrap()
                }
                Some(played) => {
                    let name = format!("Body{who}");
                    let mut newcomer = pattern.clone();
                    newcomer.about.short_description = name.as_str().into();
                    newcomer.traits.race = person.race;
                    newcomer.traits.alignment = person.estate.alignment;
                    newcomer.causes =
                        Causes::new(person.numbers(), OwnFlags::OfRace, Effects::default());
                    // Nobody comes dying: they are wounded here.
                    let (most, up) = (person.most_hit_points, Position::Standing.into());
                    let estate = &person.estate;
                    newcomer.life = Life::new(most, up, estate.experience.into(), person.levels());
                    newcomer.money = Money::new(estate.gold, estate.in_bank);
                    let [drunk, full, quenched] = estate.conditions;
                    newcomer.conditions = Conditions::new(drunk, full, quenched);
                    let name = login(known_as(who));
                    world.enter_player(name, newcomer, player(played, person.levels()))
                }
            };
            let room = world.find_room(person.at.room()).unwrap();
            let _ = world.enter(id, room).unwrap();
            ids.push(id);
        }
        let mut items = Vec::new();
        for (what, thing) in setting.things.iter().enumerate() {
            let mut item = nothing_much(what);
            item.kind = thing.kind.into();
            item.values = thing.values;
            item.weight = thing.weight.into();
            item.flags = thing.flags;
            item.rent = thing.rent.into();
            item.no_loot = thing.is_kept.into();
            for (place, effect) in item.effects.iter_mut().zip(&thing.effects) {
                *place = *effect;
            }
            let by = ids[thing.by];
            let place = match thing.comes_last {
                true => Place::Carried(by),
                false => Place::Worn(by, thing.on),
            };
            items.push(world.add_item(item, place).unwrap());
        }
        for (who, person) in setting.people.iter().enumerate() {
            let first = items.len();
            for (place, rent) in person.estate.carried.iter().enumerate() {
                let mut item = nothing_much(items.len());
                item.kind = ItemKind::Trash.into();
                item.rent = (*rent).into();
                let bag = person.estate.holds(place).map(|bag| items[first + bag]);
                let place = bag.map_or(Place::Carried(ids[who]), Place::Inside);
                items.push(world.add_item(item, place).unwrap());
            }
        }
        for (who, (id, person)) in ids.iter().zip(&setting.people).enumerate() {
            if let Some(leader) = person.follows.map(|leader| ids[leader]) {
                match person.bond {
                    Bond::Charmed => {
                        world.charm(*id, leader, Charm::ForGood).unwrap();
                    }
                    Bond::Follows | Bond::Grouped => {
                        world.follow(*id, leader).unwrap();
                    }
                }
                if person.bond == Bond::Grouped {
                    // Whoever follows somebody leads no group.
                    let _ = world.take_in(leader, leader);
                    let _ = world.take_in(leader, *id);
                }
            }
            if let Some(mount) = setting.mount_of(who) {
                seat(&mut world, *id, ids[mount]);
            }
            let mut effects = world.effects_mut(*id).unwrap();
            let (own, bonds) = Unbound::split(person.own);
            assert_eq!(bonds, AffectFlags(0), "nobody is charmed or grouped here");
            effects.set(own);
            for (of, change) in &person.under {
                effects.begin(Effect {
                    of: of.number().try_into().unwrap(),
                    left: 10,
                    change: *change,
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
            if let Some(hands) = person.bare_hands {
                effects.begin(Effect {
                    of: Skill::Form.number().try_into().unwrap(),
                    left: 0,
                    change: Change::default(),
                    lasts: Lasts::Mana {
                        cost: 1,
                        form: Form::Hands(hands),
                    },
                    bonus: 0,
                    caster: None,
                });
            }
            let life = world.character(*id).unwrap().life();
            let wound = life.hit_points() - person.hit_points;
            assert!(world.hurt(*id, wound).is_none(), "nobody comes dead");
            if person.hit_points > 0 {
                world.take_position(*id, person.position);
            }
            let left = *world.character(*id).unwrap().energy();
            world.pay_mana(*id, i32::from(left.mana()) - i32::from(person.mana));
            world.pay_movement(*id, i32::from(left.movement()) - i32::from(person.movement));
            world.gains_blows(*id, person.habits.more_blows);
            world.holds_back(*id, person.habits.held_back);
            assert!(world.block(*id, death::shouts(&person.estate)));
        }
        Ours {
            setting,
            world,
            items,
            most: vec![Most::default(); ids.len()],
            waits: Waits::default(),
            ids,
            log: Vec::new(),
            random: Drawn {
                choices: Vec::new(),
                chosen: 0,
                more: 1,
                events: Vec::new(),
            },
            woken: None,
        }
    }

    /// Makes the same people in the server, and learns from it how much they can have at most.
    pub fn enter(&mut self, server: &mut Server, choices: &[u32]) {
        self.random.choices = choices.to_vec();
        let Setting { flags, sector, .. } = self.setting;
        server.set("new");
        server.set("room 0 0");
        server.set(format_args!("room {} {}", flags.0, *sector as i64));
        for _ in 2..Where::Field as usize {
            server.set("room 0 0");
        }
        server.set(format_args!("room {} 0", RoomFlags::ARENA.0));
        server.set("field");
        for (way, to, flags) in &self.setting.exits {
            let (here, way, to) = (Where::Here as usize, *way as usize, *to as usize);
            server.set(format_args!("exit {here} {way} {to} {}", flags.0));
        }
        for (way, from, flags) in { self.setting.exits.iter() }.filter(|_| self.setting.lead_back) {
            let (from, way, here) = (
                *from as usize,
                way.opposite() as usize,
                Where::Here as usize,
            );
            server.set(format_args!("exit {from} {way} {here} {}", flags.0));
        }
        let is = |yes: bool, number: i32| if yes { number } else { 0 };
        server.set(format_args!(
            "killable {}",
            is(self.setting.is_free_for_all, 2)
        ));
        server.set(format_args!("chaos {}", is(self.setting.is_chaos_night, 1)));
        for (who, person) in self.setting.people.iter().enumerate() {
            server.set(format_args!("character {}", person.at as usize));
            server.set(format_args!("known {who} {}", known_as(who)));
            let mut be = |what: &str, value: i64| server.set(format!("be {who} {what} {value}"));
            match &person.played {
                None => {
                    be(
                        "body",
                        (MonsterFlags::ISNPC.0 | person.flags.0).cast_signed(),
                    );
                    // What the file has, as `kinds` writes it.
                    let Flags {
                        affected, immunity, ..
                    } = person.own;
                    let Immunity {
                        resistant,
                        immune,
                        susceptible,
                    } = immunity;
                    let bits = [resistant.0, immune.0, susceptible.0].map(|bits| bits.to_string());
                    let bits = bits.join(" ");
                    server.set(format_args!("record {who} {} {bits}", affected.0));
                }
                Some(played) => be_player(be, played),
            }
        }
        for (what, thing) in self.setting.things.iter().enumerate() {
            let [a, b, c, d] = thing.values;
            let (kind, flags) = (thing.kind as i64, thing.flags.0);
            let (rent, weight) = (thing.rent, thing.weight);
            server.set(format_args!(
                "item {kind} {a} {b} {c} {d} {flags} {rent} {weight}"
            ));
            if thing.is_kept {
                server.set(format_args!("kept {what}"));
            }
            if thing.falls {
                server.set(format_args!("falls {what}"));
            }
            for effect in &thing.effects {
                server.set(format_args!("apply {what} {} {}", effect.on, effect.by));
            }
            let by = thing.by;
            server.set(match thing.comes_last {
                true => format!("carry {what} {by}"),
                false => format!("wear {what} {by} {}", thing.on.number()),
            });
        }
        let mut what = self.setting.things.len();
        for (who, person) in self.setting.people.iter().enumerate() {
            let first = what;
            for (place, rent) in person.estate.carried.iter().enumerate() {
                let kind = ItemKind::Trash as i64;
                server.set(format_args!("item {kind} 0 0 0 0 0 {rent} 1"));
                match person.estate.holds(place) {
                    Some(bag) => server.set(format_args!("put {what} {}", first + bag)),
                    None => server.set(format_args!("carry {what} {who}")),
                }
                what += 1;
            }
        }
        for (who, person) in self.setting.people.iter().enumerate() {
            if let Some(leader) = person.follows {
                server.set(format_args!("follow {who} {leader}"));
            }
            if let Some(mount) = self.setting.mount_of(who) {
                server.set(format_args!("mount {who} {mount}"));
            }
            for (of, Change { on, by, flags }) in &person.under {
                let of = of.number();
                server.set(format_args!("under {who} {of} {on} {by} {flags}"));
            }
        }
        for (who, person) in self.setting.people.iter().enumerate() {
            self.set_numbers(server, who, person);
        }
        for (what, thing) in self.setting.things.iter().enumerate() {
            if thing.comes_last {
                server.set(format_args!("arm {what} {}", thing.on.number()));
                let place = Place::Worn(self.ids[thing.by], thing.on);
                self.world.put(self.items[what], place).unwrap();
            }
        }
        for (who, person) in self.setting.people.iter().enumerate() {
            if let Some(own) = person.shape_of {
                server.set(format_args!("shape {who} {own}"));
                let taken = self.world.take_shape(self.ids[own], self.ids[who], NOW);
                let _ = taken.expect("they are alone, and the monster is free");
            }
        }
        let choices: Vec<String> = choices.iter().map(u32::to_string).collect();
        server.set(format_args!("choices {}", choices.join(" ")));
        let seen = server.does("see").seen;
        self.most = (0..self.ids.len())
            .map(|who| {
                let body = seen.body(who);
                Most {
                    hit_points: body.most_hit_points.try_into().unwrap(),
                    mana: body.most_mana.try_into().unwrap(),
                    movement: body.most_movement.try_into().unwrap(),
                }
            })
            .collect();
    }

    /// All that is so of somebody in the world, in the server too.
    fn set_numbers(&self, server: &mut Server, who: Who, person: &Person) {
        let id = self.ids[who];
        let is = self.world.character(id).unwrap();
        let numbers = self.world.numbers_of(id).unwrap();
        let flags = self.world.flags_of(id).unwrap();
        let levels = is.life().levels();
        let mut classes = 0;
        for class in Class::ALL {
            let level = levels.of(class);
            if level > 0 {
                classes |= 1 << class as u32;
                server.set(format_args!("be {who} level_{} {level}", class as usize));
            }
        }
        // A monster has levels, but no class.
        let classes = if is.is_player() { classes } else { 0 };
        let bare_hands = person.bare_hands.map_or(0, strike);
        let bits = |bits: u32| i64::from(bits);
        for (what, value) in [
            ("class", classes),
            ("strength", numbers.strength.points.into()),
            ("strength_add", numbers.strength.percent.into()),
            ("dexterity", numbers.dexterity.into()),
            ("wits", numbers.intelligence.into()),
            ("race", is.traits().race.into()),
            ("max_hit", numbers.most_hit_points.into()),
            ("armor", numbers.armor.into()),
            ("to_hit", numbers.hit_bonus.into()),
            ("to_damage", numbers.damage_bonus.into()),
            ("dice", numbers.dice.into()),
            ("sides", numbers.sides.into()),
            ("attack", bare_hands),
            ("affected", flags.affected.0.cast_signed()),
            ("affected2", flags.more.0.cast_signed()),
            ("immune", bits(flags.immunity.immune.0)),
            ("resists", bits(flags.immunity.resistant.0)),
            ("suffers", bits(flags.immunity.susceptible.0)),
            ("hit", is.life().hit_points().into()),
            ("mana", is.energy().mana().into()),
            ("move", is.energy().movement().into()),
            ("position", is.life().position().number().into()),
            ("flees", person.flight.number()),
            ("attacks", is.traits().attacks.into()),
            ("bonus", person.habits.more_blows.into()),
            (
                "clear",
                person.habits.rushes_to.map_or(0, |room| 2 + room as i64),
            ),
            ("dozes", person.habits.dozes.into()),
            // What they see is asked of the server itself.
            ("sees", -1),
        ] {
            server.set(format_args!("be {who} {what} {value}"));
        }
        let mut be = |what: &str, value: i64| server.set(format!("be {who} {what} {value}"));
        be("held_back", person.habits.held_back.into());
        let [gold, bank] = self.gold(id);
        be("gold", gold);
        be("bank", bank);
        be("experience", is.life().experience());
        be("weight", numbers.weight.into());
        be("alignment", is.traits().alignment.into());
        for (what, value) in ["drunk", "full", "quenched"]
            .iter()
            .zip(self.conditions(id))
        {
            be(what, value);
        }
        death::be(&person.estate, be);
        for (which, comes) in person.habits.does.iter().enumerate() {
            server.set(format_args!("be {who} does_{which} {}", comes.number()));
        }
    }

    fn place(&self, who: CharacterId) -> Who {
        self.ids.iter().position(|id| *id == who).unwrap()
    }

    fn number(&self, who: CharacterId) -> i64 {
        self.place(who).try_into().unwrap()
    }

    fn part(&mut self, name: &str, about: Vec<i64>) {
        self.random.events.push(Event::Part(name.to_owned(), about));
    }

    /// The team that a program gives to one of them.
    pub fn team(&mut self, server: &mut Server, who: Who, number: i64) {
        server.set(format_args!("be {who} team {number}"));
        let owner = Owner::Character(self.ids[who]);
        self.world
            .leaves_variable(owner, b"ctf_team", Value::Number(number));
    }

    pub fn does(&mut self, step: Step) -> Came {
        self.log.clear();
        let ids = self.ids.clone();
        let fate = match step {
            Step::Begins(who, whom) => {
                fight::begin(self, ids[who], ids[whom]);
                None
            }
            Step::Eye(reader, who) => {
                let reader = ids[reader];
                assert_eq!(self.world.opponent(reader), Some(ids[who]));
                let _ = game::monsters::palm::turn(self, reader).expect("the reader lives");
                None
            }
            Step::Stops(who) => {
                fight::stop(self, ids[who]);
                None
            }
            Step::Strikes(blow, by, who) => {
                fight::strike(self, ids[by], ids[who], blow);
                None
            }
            Step::Hurts(by, who, points, with) => {
                if let Means::Aura(aura) = with {
                    let hit = self.feels_aura(ids[by], ids[who], points, aura);
                    self.part("aura", vec![self.number(ids[who]), hit.into()]);
                }
                Some(fight::damage(self, ids[by], ids[who], points, with))
            }
            Step::Shoots(by, who, points, with) => {
                Some(fight::shot(self, ids[by], ids[who], points, with))
            }
            Step::Explodes(who, points) => {
                fight::hurts_oneself(self, ids[who], points, SHARDS);
                None
            }
            Step::Throws {
                by,
                whom,
                thing,
                way,
                rooms,
            } => {
                let item = self.items[thing];
                let on = self.setting.things[thing].on;
                self.world.take_off(ids[by], &[on]);
                self.reaches(ids[by], ids[whom], Missile { item, way, rooms });
                None
            }
            Step::Holds(who) => {
                assert!(self.world.hold(ids[who]), "whoever can is asked");
                None
            }
            Step::Hates(who, whom) => {
                let hate = Feeling::Hate;
                self.world.begins_to_feel(hate, ids[who], ids[whom]);
                None
            }
            Step::Charges(who, whom) => {
                let north = Direction::North;
                self.world.charge(ids[who], ids[whom], north).unwrap();
                None
            }
            Step::Round => {
                fight::round(self);
                None
            }
            Step::Poison(pulse) => {
                fight::poison(self, Tick(pulse).of_the_hour());
                None
            }
            Step::IsTrapped(who) => {
                fight::dies_in_a_trap(self, ids[who], NOW);
                None
            }
            Step::Dies {
                who,
                hit_points,
                is_murdered,
            } => {
                let has = self.world.character(ids[who]).unwrap().life().hit_points();
                let death = self.world.hurt(ids[who], has - hit_points);
                let death = death
                    .expect("so many hit points are not enough")
                    .unrewarded();
                let death = match is_murdered {
                    true => death.for_the_morgue(),
                    false => death,
                };
                fight::dies(self, death);
                None
            }
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        self.waits.take(&mut self.world);
        Came {
            events: gathered(std::mem::take(&mut self.random.events)),
            then: Then {
                is_over: fate.map(|fate| fate == Fate::Died),
                log: self.log.clone(),
                people: ids.iter().map(|who| self.body(*who)).collect(),
                list: self
                    .world
                    .fights()
                    .map(|(who, _)| self.place(who))
                    .collect(),
                charging: self
                    .world
                    .charges()
                    .map(|(who, _)| self.place(who))
                    .collect(),
                lies: self.lies_there(),
            },
        }
    }

    /// What comes of something that somebody does.
    fn comes(&mut self, who: CharacterId, how: Flight) {
        match how {
            Flight::Stays => {}
            Flight::Leaves => {
                self.leaves(who);
            }
            Flight::OtherLeaves => {
                if let Some(other) = self.world.opponent(who) {
                    self.leaves(other);
                }
            }
            Flight::Gets(room) => {
                let room = self.world.find_room(room.room()).unwrap();
                let _ = self.world.enter(who, room).unwrap();
            }
        }
    }

    fn leaves(&mut self, who: CharacterId) {
        let (_, left) = self.world.extract_unsaved(who, Things::Go).unwrap();
        fight::stop_all(self, left.ends);
    }

    /// Whom a monster picks, as `pick` of the driver has it.
    pub fn picks(&self, who: Who, how: Pick) -> Option<Who> {
        let who = self.ids[who];
        let whom = match how {
            Pick::Prey(prey) => prey.find(self, who),
            Pick::Attacker => fight::attacker(&self.world, who),
        };
        whom.map(|whom| self.place(whom))
    }

    fn others(&self, are: impl Fn(CharacterId) -> bool) -> Vec<Who> {
        let there = self.ids.iter().enumerate();
        let there = there.filter(|(_, id)| self.world.character(**id).is_some());
        let who = there.filter(|(_, id)| are(**id));
        who.map(|(who, _)| who).collect()
    }

    /// The limit the eye can change and the one a player sees, which includes age.
    pub fn hit_point_limits(&self, who: Who) -> (i64, i64) {
        let id = self.ids[who];
        let raw = self.world.numbers_of(id).unwrap().most_hit_points;
        (raw.into(), self.world.most_hit_points(id, NOW).into())
    }

    fn body(&self, id: CharacterId) -> Option<Body> {
        let world = &self.world;
        let is = world.character(id)?;
        if world.body_of(id) != id {
            return Some(Body::waiting());
        }
        let flags = world.flags_of(id)?;
        let room = world.room(world.room_of(id)?)?.number();
        let one = |who: Option<CharacterId>| who.map(|who| self.place(who));
        let worn = Slot::ALL.iter().filter_map(|slot| world.worn(id, *slot));
        let worn = worn.map(|worn| self.items.iter().position(|item| *item == worn).unwrap());
        let effects = is.causes().effects().list().iter();
        Some(Body {
            room: in_the_driver(room),
            position: is.life().position().number().into(),
            hit_points: is.life().hit_points().into(),
            mana: is.energy().mana().into(),
            movement: is.energy().movement().into(),
            fights: one(world.opponent(id)),
            leader: one(world.leader(id)),
            mount: one(world.mount(id)),
            attacked_first: world.is_aggressor(id),
            affected: [flags.affected.0.cast_signed(), flags.more.0.cast_signed()],
            spells: effects.map(|(_, effect)| effect.of.into()).collect(),
            waits: self.waits.of(world, id, is.is_player()),
            hates: self.others(|other| world.feels(Feeling::Hate, id, other)),
            holds: one(world.captive(id)),
            more_blows: world.more_blows(id).into(),
            roams: is.traits().flags.has(MonsterFlags::ROAM),
            worn: worn.collect(),
            carries: world.items_in(Place::Carried(id)).count(),
            gold: self.gold(id),
            experience: is.life().experience(),
            alignment: is.traits().alignment.into(),
            conditions: self.conditions(id).to_vec(),
            kills: world.player_of(id).map_or([0; 2], |player| {
                [player.kills.count, player.kills.killed].map(i64::from)
            }),
            deeds: world
                .player_of(id)
                .map_or(PlayerFlags(0), |player| deeds(player.settings.flags)),
        })
    }
}

/// The name with which a player logs in, or the words that mean a monster. Everybody else reads another
/// one. Letters only, as it is the name of a file.
fn known_as(who: Who) -> String {
    format!("Known{}", char::from(b'a' + who as u8))
}

/// The room that the driver calls so.
fn numbered(room: usize) -> RoomNumber {
    match room == Where::Field as usize {
        true => RoomNumber(FIELD as i64),
        false => room_number(room),
    }
}

/// The number of a room there.
fn in_the_driver(RoomNumber(room): RoomNumber) -> usize {
    match usize::try_from(room).unwrap() {
        FIELD => Where::Field as usize,
        room => room - FIRST_ROOM,
    }
}

/// The item with this number in the driver.
fn nothing_much(what: usize) -> Item {
    let mut item = blank(ItemNumber::NONE);
    let name = format!("thing{what}");
    item.name = format!("{name} word").as_str().into();
    item.short_description = name.as_str().into();
    item.weight = 1.into();
    item
}

fn be_player(mut be: impl FnMut(&str, i64), played: &Played) {
    be("listens", 1);
    be("trust", played.is_god.into());
    be("flags", played.flags.0.cast_signed());
    be("wimpy", played.wimpy.into());
    be("town", played.home.into());
    for (skill, learned) in &played.learned {
        be(&format!("skill_{}", skill.number()), (*learned).into());
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Sweeps for Ours<'_> {
    fn wake(&mut self, zone: ZoneNumber) {
        assert!(self.world.is_open(zone), "nothing sweeps a zone here");
        self.woken = Some(zone);
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        let own = self.world.who_is(who);
        match self.setting.people[self.place(own)].played {
            Some(_) if self.world.body_of(own) == who => Attention::Reads,
            _ => Attention::Away,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let there = self.ids.iter().zip(&self.setting.people).rev();
        let there =
            there.filter(|(who, is)| is.played.is_some() && self.world.character(**who).is_some());
        there.map(|(who, _)| self.world.body_of(*who)).collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let text = std::str::from_utf8(text).unwrap().to_owned();
        let who = self.place(self.world.who_is(who));
        let read = Event::Told("read".to_owned(), Some(who), text);
        self.random.events.push(read);
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody watches, and yet {what:?}");
    }

    fn keep(&mut self, line: LogLine<'_>) {
        // The server's is read by lines, and some of its texts end with one more.
        let text = String::from_utf8(line.text().to_vec()).unwrap();
        self.log.push(text.trim_end().to_owned());
    }
}

impl Chances for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Flees for Ours<'_> {
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.part("flee", vec![self.number(who)]);
        self.comes(who, self.setting.people[self.place(who)].flight);
        self.world.still_there(who)
    }
}

impl fight::Breaks for Ours<'_> {
    fn breaks(&mut self, who: CharacterId, item: ItemId) {
        let what = self.items.iter().position(|one| *one == item).unwrap();
        self.part("scrap", vec![self.number(who), what.try_into().unwrap()]);
        self.world.remove_item(item).unwrap();
    }
}

impl fight::Scene for Ours<'_> {
    fn texts(&self) -> &[template::Blow] {
        &crate::deeds::shipped().blows
    }

    fn does(&mut self, who: CharacterId, besides: Besides, whom: CharacterId) {
        let flags = self.world.character(who).unwrap().traits().flags;
        let name = match besides {
            Besides::Special if !flags.has(MonsterFlags::SPEC) => return,
            Besides::Special => "special",
            Besides::Health => "health",
            Besides::Program => "fight1",
            Besides::Script => "fight2",
            Besides::Items => "items",
        };
        self.part(name, vec![self.number(who), self.number(whom)]);
        let does = self.setting.people[self.place(who)].habits.does;
        self.comes(who, does[besides as usize]);
    }

    fn rushes(&mut self, who: CharacterId, direction: Direction) {
        let direction = direction as i64;
        self.part("clear", vec![self.number(who), direction]);
        let to = self.setting.people[self.place(who)].habits.rushes_to;
        if let Some(room) = to {
            self.part("move", vec![self.number(who), direction + 1]);
            let room = self.world.find_room(room.room()).unwrap();
            let _ = self.world.enter(who, room).unwrap();
            if self.setting.people[self.place(who)].habits.dozes {
                self.world.take_position(who, Position::Sleeping);
            }
        }
    }

    fn stops_following(&mut self, who: CharacterId) {
        let leader = self.world.stop_following(who).unwrap();
        self.part("unfollow", vec![self.number(who), self.number(leader)]);
    }

    fn wears(&mut self, who: CharacterId, with: Means, damage: i32) {
        let with = with.number().into();
        self.part("wear", vec![self.number(who), with, damage.into()]);
    }

    fn poisons(&mut self, level: u8, by: CharacterId, who: CharacterId) {
        let about = vec![level.into(), self.number(by), self.number(who)];
        self.part("poison", about);
    }
}

impl LetsOut for Ours<'_> {
    fn lets_out(&mut self, spell: Unleashed) {
        let &Working {
            spell,
            level,
            source,
            caster,
            on: Some(Goal::Somebody(on)),
        } = spell.working()
        else {
            panic!("a weapon strikes somebody: {spell:?}");
        };
        let mut about = vec![level.into(), self.number(caster), self.number(on)];
        let room = self.world.room_of(on).and_then(|id| self.world.room(id));
        let room = room.map_or(-1, |room| in_the_driver(room.number()) as i64);
        about.extend([spell.number().into(), source as i64, room]);
        self.part("spell", about);
        self.comes(on, self.setting.people[self.place(on)].flight);
    }
}

// ---- The server ----

/// What the driver is asked, and whether its answer says anything.
fn request(step: Step, fights: impl Fn(Who) -> Option<Who>) -> (String, bool) {
    match step {
        Step::Begins(who, whom) => (format!("start {who} {whom}"), false),
        Step::Eye(reader, who) => (format!("eye {reader} {who}"), false),
        Step::Stops(who) => (format!("stop {who}"), false),
        Step::Strikes(blow, by, who) => {
            let (how, with): (_, i32) = match blow {
                Blow::Plain => ("blow", -1),
                Blow::OffHand => ("blow", Skill::DualWield.number().into()),
                Blow::Backstab => ("blow", Skill::Backstab.number().into()),
                Blow::Missile => ("throw", -1),
            };
            (format!("{how} {by} {who} {with}"), false)
        }
        Step::Hurts(by, who, points, Means::Aura(aura)) => {
            (format!("aura {by} {who} {points} {}", aura.number()), true)
        }
        Step::Hurts(by, who, points, with) => (
            format!("damage {by} {who} {points} {}", with.number()),
            true,
        ),
        Step::Shoots(by, who, points, with) => (
            format!("missile {by} {who} {points} {}", with.number()),
            true,
        ),
        Step::Explodes(who, points) => {
            (format!("oneself {who} {points} {}", SHARDS.number()), false)
        }
        Step::Throws {
            by,
            whom,
            thing,
            way,
            rooms,
        } => {
            let way = way as usize;
            (format!("shot {by} {whom} {thing} {way} {rooms}"), false)
        }
        Step::Holds(who) => {
            let whom = fights(who).expect("whoever holds fights somebody");
            (format!("hold {who} {whom}"), false)
        }
        Step::Hates(who, whom) => (format!("hate {who} {whom}"), false),
        Step::Charges(who, whom) => (format!("charge {who} {whom}"), false),
        Step::Round => ("round".to_owned(), false),
        Step::Poison(pulse) => (format!("poison {pulse}"), false),
        Step::IsTrapped(who) => (format!("trap {who}"), false),
        Step::Dies { who, .. } => (format!("die {who}"), false),
    }
}

/// All that somebody reads until something else happens is one text.
fn gathered(all: Vec<Event>) -> Vec<Event> {
    let mut events: Vec<Event> = Vec::new();
    let mut read: BTreeMap<Who, String> = BTreeMap::new();
    let flush = |events: &mut Vec<Event>, read: &mut BTreeMap<Who, String>| {
        let texts = std::mem::take(read)
            .into_iter()
            .filter(|(_, text)| !text.is_empty());
        events.extend(texts.map(|(who, text)| Event::Told("read".to_owned(), Some(who), text)));
    };
    for event in all {
        if let Event::Told(how, Some(who), text) = &event
            && how == "read"
        {
            *read.entry(*who).or_default() += text;
        } else {
            flush(&mut events, &mut read);
            events.push(event);
        }
    }
    flush(&mut events, &mut read);
    events
}

/// The same step in the server. `fights` says whom somebody fights before it.
pub fn theirs(server: &mut Server, step: Step, fights: impl Fn(Who) -> Option<Who>) -> Came {
    let before = server.log().len();
    if let Step::Dies {
        who,
        hit_points,
        is_murdered,
    } = step
    {
        death::has_died(server, who, hit_points.into(), is_murdered);
    }
    let (request, answers) = request(step, fights);
    // The driver answers only what the server does by itself.
    let request = if matches!(step, Step::Holds(_) | Step::Hates(..)) {
        server.set(request);
        "see".to_owned()
    } else {
        request
    };
    let Answer {
        events: all,
        answer,
        seen,
    } = server.does(request);
    let is_asked_of_ours = |event: &Event| match event {
        Event::Told(how, who, _) => match how.as_str() {
            "read" => who.is_some(),
            how => killed::TOLD.contains(&how),
        },
        // What is told is read, and whoever falls or gets up does so in the server's own way.
        Event::Act { .. } => false,
        // For the last one the driver writes it into their flags.
        Event::Part(name, _) => {
            let name = name.as_str();
            let is_ours = ["fall", "stand", "hunt"].contains(&name);
            !(is_ours || death::FOR_OTHERS.contains(&name) || killed::FOR_OTHERS.contains(&name))
        }
        Event::Drew(..) => true,
    };
    let mut events = gathered(all.into_iter().filter(is_asked_of_ours).collect());
    for event in &mut events {
        if let Event::Part(name, about) = event {
            death::as_ours(name, about);
        }
    }
    let body = |body: &Option<crate::combat::Body>| {
        let body = body.as_ref()?;
        let flags = MonsterFlags(body.body.cast_unsigned());
        let Some(room) = body.room else {
            return Some(Body::waiting());
        };
        Some(Body {
            room,
            position: body.position,
            hit_points: body.hit,
            mana: body.mana,
            movement: body.movement,
            fights: body.fights,
            leader: body.leader,
            mount: body.mount,
            attacked_first: flags.has(MonsterFlags::PATTACK),
            affected: body.affected,
            spells: body.spells.clone(),
            waits: body.waits,
            hates: body.hates.clone(),
            holds: body.holds,
            more_blows: body.more_blows,
            roams: flags.has(MonsterFlags::ROAM),
            worn: body.worn.iter().filter_map(|worn| *worn).collect(),
            carries: body.carried.len(),
            gold: body.gold,
            experience: body.experience,
            alignment: body.alignment,
            conditions: body.conditions.clone(),
            kills: [body.kills[0], body.kills[1]],
            deeds: deeds(PlayerFlags(body.chosen.cast_unsigned())),
        })
    };
    let log = server.log().split_off(before);
    let log = log.lines().filter_map(|line| line.split_once(" :: "));
    // What the server notes of spells goes into a folder that the driver has not.
    let log = log.filter(|(_, line)| !line.starts_with("Error in fil_log!"));
    Came {
        events,
        then: Then {
            is_over: answers.then_some(answer != 0),
            log: log.map(|(_, line)| line.to_owned()).collect(),
            people: seen.characters.iter().map(body).collect(),
            list: seen.combat.iter().map(|who| who.unwrap()).collect(),
            charging: seen.charging.iter().map(|who| who.unwrap()).collect(),
            lies: death::lies_there(&seen),
        },
    }
}

/// Flags that somebody has of their own.
pub fn own(affected: AffectFlags, more: MoreAffectFlags, immunity: Immunity) -> Flags {
    Flags {
        affected,
        more,
        immunity,
    }
}
