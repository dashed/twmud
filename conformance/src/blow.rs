//! A blow, and all that comes of it, in the C++ server (`drive/combat.c`) and with `game::fight`:
//! who is around, what they have, and what happens, from both ends.
//!
//! The people of a test are made in a [`World`] first. The server gets the numbers that they have
//! there, with all that is added to them. What the rest of the game would do is told as the driver
//! tells it. Both are compared up to a death: what comes of that is another part.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::OnceLock;

use game::class::{Class, Levels};
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Form, Hands, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::fight::{self, Besides, Blow, Fate, Means, Most};
use game::monsters::prey::Prey;
use game::random::{Chances, Random};
use game::sight::{Rank, View};
use game::skills::Skill;
use game::slot::Slot;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::{ItemKind, Sector};
use game::world::flags::{
    AffectFlags, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::live::{Causes, Charm, Feeling, Life, OwnFlags, Player, Unbound};
use game::world::live::{CharacterId, Death, Item, ItemId, Place, RoomId, Things, World};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber};
use game::world::template::{self, Deeds, Immunity};
use rules::position::Position;

use crate::combat::{Answer, Event, Server};
use crate::land::strike;
use crate::places::Lowest;
use crate::repo;
use crate::session::login;
use crate::world::{NOW, body, files, room_number, small};

/// The first who came is 0.
pub type Who = usize;

/// The three rooms, with their numbers in the driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Where everybody comes to who has no other home.
    Temple,
    Here,
    Near,
}

impl Where {
    fn room(self) -> RoomNumber {
        room_number(self as usize)
    }
}

/// What becomes of somebody who flees.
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
    /// So many more they have in their next turn, and for so many pulses they only strike.
    pub more_blows: i16,
    pub held_back: u32,
    /// What comes of each thing that they do besides, in the order of [`Besides`].
    pub does: [Flight; 5],
    /// Whether they get out of a grip, each time that it is asked.
    pub struggles_free: bool,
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
    pub rides: Option<Who>,
    /// Whether they stay up, each time that it is asked.
    pub stays_mounted: bool,
    pub flight: Flight,
    pub habits: Habits,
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
    pub effects: Vec<template::Effect>,
    /// They have it with them, and put it on when all else is said. Then a weapon makes a monster as
    /// strong as it needs in both, and not only here.
    pub comes_last: bool,
}

#[derive(Clone, Debug)]
pub struct Setting {
    pub flags: RoomFlags,
    pub sector: Sector,
    pub people: Vec<Person>,
    pub things: Vec<Thing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Begins(Who, Who),
    Stops(Who),
    Strikes(Blow, Who, Who),
    /// By whom, whom, how much and with what.
    Hurts(Who, Who, i32, Means),
    Shoots(Who, Who, i32, Means),
    /// Somebody holds whom they fight.
    Holds(Who),
    Hates(Who, Who),
    Charges(Who, Who),
    Round,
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub held_back: bool,
    /// They leave their zone. In a round they only begin to if they begin to hunt.
    pub roams: bool,
    /// By their numbers in the driver.
    pub worn: Vec<usize>,
}

/// What came of a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Came {
    /// Draws, what each has read between two of them, and what other parts do. Up to a death.
    pub events: Vec<Event>,
    /// None if somebody died.
    pub then: Option<Then>,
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
}

/// Of the driver: a death begins.
const KILLED: &str = "killed";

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

fn texts() -> &'static [template::Blow] {
    static DEEDS: OnceLock<Deeds> = OnceLock::new();
    let load = || Deeds::load(&files(&repo().join("lib")));
    &DEEDS
        .get_or_init(|| load().unwrap_or_else(|e| panic!("{e}")))
        .blows
}

/// The setting in a [`World`], and what `game::fight` asks of the rest of the game.
pub struct Ours<'a> {
    setting: &'a Setting,
    world: World,
    ids: Vec<CharacterId>,
    items: Vec<ItemId>,
    most: Vec<Most>,
    waits: Vec<i64>,
    log: Vec<String>,
    random: Drawn,
    is_killed: bool,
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
        write!(all, "#{}\n{name}{name}{name}~\n", who + 1).unwrap();
        let (flags, affected) = (is.flags.0, is.own.affected.0);
        let attacks = is.habits.attacks;
        writeln!(all, "{flags} {affected} 0 A {attacks}").unwrap();
        let (hits, armor, hit_points) = (20 - is.hit_bonus, is.armor, is.most_hit_points);
        write!(all, "{} {hits} {armor} {hit_points} ", is.warrior).unwrap();
        writeln!(all, "{}d{}{:+}", is.dice, is.sides, is.damage_bonus).unwrap();
        let (resistant, immune, susceptible) = (resistant.0, immune.0, susceptible.0);
        writeln!(
            all,
            "-1 0 0 {}\n8 8 3 {resistant} {immune} {susceptible}",
            is.race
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
    player.home.town = played.home;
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
        let mut world = World::new(small(&kinds(setting)));
        let here = world.find_room(Where::Here.room()).unwrap();
        let here = world.room_mut(here).unwrap();
        here.sector = setting.sector.into();
        here.flags = setting.flags;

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
                    newcomer.causes =
                        Causes::new(person.numbers(), OwnFlags::OfRace, Effects::default());
                    // Nobody comes dying: they are wounded here.
                    let (most, up) = (person.most_hit_points, Position::Standing.into());
                    newcomer.life = Life::new(most, up, 0, person.levels());
                    world.enter_player(login(&name), newcomer, player(played, person.levels()))
                }
            };
            let room = world.find_room(person.at.room()).unwrap();
            let _ = world.enter(id, room).unwrap();
            ids.push(id);
        }
        let mut items = Vec::new();
        for (what, thing) in setting.things.iter().enumerate() {
            let mut item = Item::new(ItemNumber::NONE);
            item.short_description = format!("thing{what}").as_str().into();
            item.kind = thing.kind.into();
            item.values = thing.values;
            item.weight = thing.weight;
            item.flags = thing.flags;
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
        for (id, person) in ids.iter().zip(&setting.people) {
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
            if let Some(mount) = person.rides {
                world.ride(*id, ids[mount]).unwrap();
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
        }
        Ours {
            setting,
            world,
            items,
            most: vec![Most::default(); ids.len()],
            waits: vec![0; ids.len()],
            ids,
            log: Vec::new(),
            random: Drawn {
                choices: Vec::new(),
                chosen: 0,
                more: 1,
                events: Vec::new(),
            },
            is_killed: false,
        }
    }

    /// Makes the same people in the server, and learns from it how much they can have at most.
    pub fn enter(&mut self, server: &mut Server, choices: &[u32]) {
        self.random.choices = choices.to_vec();
        let Setting { flags, sector, .. } = self.setting;
        server.set("new");
        server.set("room 0 0");
        server.set(format_args!("room {} {}", flags.0, *sector as i64));
        server.set("room 0 0");
        for (who, person) in self.setting.people.iter().enumerate() {
            server.set(format_args!("character {}", person.at as usize));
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
            let weight = thing.weight;
            server.set(format_args!(
                "item {kind} {a} {b} {c} {d} {flags} 0 {weight}"
            ));
            for effect in &thing.effects {
                server.set(format_args!("apply {what} {} {}", effect.on, effect.by));
            }
            let by = thing.by;
            server.set(match thing.comes_last {
                true => format!("carry {what} {by}"),
                false => format!("wear {what} {by} {}", thing.on.number()),
            });
        }
        for (who, person) in self.setting.people.iter().enumerate() {
            if let Some(leader) = person.follows {
                server.set(format_args!("follow {who} {leader}"));
            }
            if let Some(mount) = person.rides {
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
            ("rides", person.stays_mounted.into()),
            ("flees", person.flight.number()),
            ("attacks", is.traits().attacks.into()),
            ("bonus", person.habits.more_blows.into()),
            ("saves", person.habits.struggles_free.into()),
            (
                "clear",
                person.habits.rushes_to.map_or(0, |room| 2 + room as i64),
            ),
            ("dozes", person.habits.dozes.into()),
        ] {
            server.set(format_args!("be {who} {what} {value}"));
        }
        if person.played.is_none() {
            let held_back = person.habits.held_back;
            server.set(format_args!("be {who} delay {held_back}"));
        }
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

    fn level(&self, who: CharacterId) -> i64 {
        self.world.character(who).unwrap().life().level().into()
    }

    fn part(&mut self, name: &str, about: Vec<i64>) {
        self.random.events.push(Event::Part(name.to_owned(), about));
    }

    pub fn does(&mut self, step: Step) -> Came {
        self.log.clear();
        let ids = self.ids.clone();
        let fate = match step {
            Step::Begins(who, whom) => {
                fight::begin(self, ids[who], ids[whom]);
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
                Some(fight::damage(self, ids[by], ids[who], points, with))
            }
            Step::Shoots(by, who, points, with) => {
                Some(fight::shot(self, ids[by], ids[who], points, with))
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
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        let mut events = gathered(std::mem::take(&mut self.random.events));
        if self.is_killed {
            let end = events.iter().position(is_killing).unwrap();
            events.truncate(end + 1);
            assert_ne!(fate, Some(Fate::Lives), "they were killed");
        }
        Came {
            events,
            then: (!self.is_killed).then(|| Then {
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
            }),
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
        let (_, left) = self.world.extract_character(who, Things::Go).unwrap();
        for attacker in left.attackers {
            fight::stop(self, attacker);
        }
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

    fn body(&self, id: CharacterId) -> Option<Body> {
        let world = &self.world;
        let is = world.character(id)?;
        let flags = world.flags_of(id)?;
        let room = world.room(world.room_of(id)?)?.number();
        let one = |who: Option<CharacterId>| who.map(|who| self.place(who));
        let worn = Slot::ALL.iter().filter_map(|slot| world.worn(id, *slot));
        let worn = worn.map(|worn| self.items.iter().position(|item| *item == worn).unwrap());
        let effects = is.causes().effects().list().iter();
        Some(Body {
            room: usize::try_from(room.0 - Where::Temple.room().0).unwrap(),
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
            waits: self.waits[self.place(id)],
            hates: self.others(|other| world.feels(Feeling::Hate, id, other)),
            holds: one(world.captive(id)),
            more_blows: world.more_blows(id).into(),
            held_back: world.is_held_back(id),
            roams: is.traits().flags.has(MonsterFlags::ROAM),
            worn: worn.collect(),
        })
    }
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

fn is_killing(event: &Event) -> bool {
    matches!(event, Event::Part(name, _) if name == KILLED)
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn rank(&self, who: CharacterId) -> Rank {
        let player = self.world.character(who).and_then(|is| is.player());
        Rank {
            trust: player.map_or(0, |player| player.rank.trust.into()),
            ..Rank::default()
        }
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        match self.setting.people[self.place(who)].played {
            Some(_) => Attention::Reads,
            None => Attention::Away,
        }
    }

    fn sees_colors(&self, who: CharacterId) -> bool {
        self.world.has_chosen(who, PlayerFlags::COLOR)
    }

    fn playing(&self) -> Vec<CharacterId> {
        unreachable!("nothing in a blow is for everybody")
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let text = std::str::from_utf8(text).unwrap().to_owned();
        let read = Event::Told("read".to_owned(), Some(self.place(who)), text);
        self.random.events.push(read);
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody watches, and yet {what:?}");
    }

    fn log(&mut self, text: &[u8]) {
        // The server's is read by lines, and some of its texts end with one more.
        let text = String::from_utf8(text.to_vec()).unwrap();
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

impl fight::Scene for Ours<'_> {
    fn texts(&self) -> &[template::Blow] {
        texts()
    }

    fn most(&self, who: CharacterId) -> Most {
        self.most[self.place(who)]
    }

    fn stays_mounted(&mut self, rider: CharacterId, by: i32) -> bool {
        let who = self.place(rider);
        self.part("ride", vec![self.number(rider), by.into()]);
        self.setting.people[who].stays_mounted
    }

    fn waits(&mut self, who: CharacterId, pulses: u32) {
        let who = self.place(who);
        self.waits[who] = pulses.into();
    }

    fn flees(&mut self, who: CharacterId) {
        self.part("flee", vec![self.number(who)]);
        self.comes(who, self.setting.people[self.place(who)].flight);
    }

    fn looks(&mut self, who: CharacterId) {
        self.part("look", vec![self.number(who)]);
    }

    fn struggles_free(&mut self, who: CharacterId, captor: CharacterId) -> bool {
        let bind = Skill::Bind.number().into();
        self.part("save", vec![self.number(captor), self.number(who), bind, 0]);
        self.setting.people[self.place(who)].habits.struggles_free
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

    fn breaks(&mut self, who: CharacterId, item: ItemId) {
        let what = self.items.iter().position(|one| *one == item).unwrap();
        self.part("scrap", vec![self.number(who), what.try_into().unwrap()]);
        self.world.remove_item(item).unwrap();
    }

    fn poisons(&mut self, level: u8, by: CharacterId, who: CharacterId) {
        let about = vec![level.into(), self.number(by), self.number(who)];
        self.part("poison", about);
    }

    fn lets_out(&mut self, spell: Skill, by: CharacterId, on: CharacterId) {
        let spell = spell.number().into();
        let about = vec![self.level(by), self.number(by), self.number(on), spell];
        self.part("spell", about);
    }

    fn dies(&mut self, death: Death, _: CharacterId, _: Means) {
        self.part(KILLED, Vec::new());
        self.is_killed = true;
        let corpse = Item::new(ItemNumber::NONE);
        let buried = self.world.bury(death.unrewarded(), corpse, &mut Lowest);
        assert!(buried.is_some(), "they died twice");
    }
}

// ---- The server ----

/// What the driver is asked, and whether its answer says anything.
fn request(step: Step, fights: impl Fn(Who) -> Option<Who>) -> (String, bool) {
    match step {
        Step::Begins(who, whom) => (format!("start {who} {whom}"), false),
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
        Step::Hurts(by, who, points, with) => (
            format!("damage {by} {who} {points} {}", with.number()),
            true,
        ),
        Step::Shoots(by, who, points, with) => (
            format!("missile {by} {who} {points} {}", with.number()),
            true,
        ),
        Step::Holds(who) => {
            let whom = fights(who).expect("whoever holds fights somebody");
            (format!("hold {who} {whom}"), false)
        }
        Step::Hates(who, whom) => (format!("hate {who} {whom}"), false),
        Step::Charges(who, whom) => (format!("charge {who} {whom}"), false),
        Step::Round => ("round".to_owned(), false),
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
        if let Event::Told(_, Some(who), text) = &event {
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
        Event::Told(how, who, _) => how == "read" && who.is_some(),
        // What is told is read, and whoever falls or gets up does so in the server's own way.
        Event::Act { .. } => false,
        // For the last one the driver writes it into their flags.
        Event::Part(name, _) => !["fall", "stand", "hunt"].contains(&name.as_str()),
        Event::Drew(..) => true,
    };
    let mut events = gathered(all.into_iter().filter(is_asked_of_ours).collect());
    let killing = events.iter().position(is_killing);
    if let Some(killing) = killing {
        events.truncate(killing + 1);
    }
    let is_killed = killing.is_some();
    let body = |body: &Option<crate::combat::Body>| {
        let body = body.as_ref()?;
        let flags = MonsterFlags(body.body.cast_unsigned());
        Some(Body {
            room: body.room.expect("a room"),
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
            waits: if body.held_back > 0 { 0 } else { body.waits },
            hates: body.hates.clone(),
            holds: body.holds,
            more_blows: body.more_blows,
            held_back: body.held_back > 0,
            roams: flags.has(MonsterFlags::ROAM),
            worn: body.worn.iter().filter_map(|worn| *worn).collect(),
        })
    };
    let log = server.log().split_off(before);
    let log = log.lines().filter_map(|line| line.split_once(" :: "));
    Came {
        events,
        then: (!is_killed).then(|| Then {
            is_over: answers.then_some(answer != 0),
            log: log.map(|(_, line)| line.to_owned()).collect(),
            people: seen.characters.iter().map(body).collect(),
            list: seen.combat.iter().map(|who| who.unwrap()).collect(),
            charging: seen.charging.iter().map(|who| who.unwrap()).collect(),
        }),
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
