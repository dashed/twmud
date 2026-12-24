//! A spell goes off, in the C++ server (`drive/spells.c`) and with `game::spells::working`: who is
//! around, and all that comes of it, from both ends.

use std::fmt::Write;

use game::class::{Class, Classes};
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Lasts};
use game::effects::numbers::Numbers;
use game::random::Random;
use game::sight::{Rank, View};
use game::skills::Skill;
use game::spells::working::{Fate, Magic, Source, Working, work};
use game::telling::{Attention, Connections, Noticed};
use game::world::code::Sector;
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags, RoomFlags};
use game::world::live::{Causes, CharacterId, Item, Life, Newcomer, OwnFlags};
use game::world::live::{Player, RoomId, Things, World};
use game::world::number::{ItemNumber, RoomNumber};
use game::world::template::Immunity;
use rules::position::Position;

use crate::drive::{Program, numbers};
use crate::places::{Lowest, MONSTER, definitions};
use crate::session::login;
use crate::world::{NOW, Seeded};

/// Where somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Where the spell goes off.
    Here,
    /// In another room of the same zone.
    Near,
    Far,
}

impl Place {
    fn room(self) -> RoomNumber {
        RoomNumber(match self {
            Place::Here => 1,
            Place::Near => 2,
            Place::Far => 1000,
        })
    }
}

/// Somebody who is around. The first of them lets out the spell.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub place: Place,
    pub is_monster: bool,
    pub is_god: bool,
    pub classes: Classes,
    pub constitution: i8,
    pub immunity: Immunity,
    /// Added to each of the five saving throws.
    pub saving_throws: [i16; 5],
    /// Below 1 they lie as their wounds have it.
    pub hit_points: i32,
    /// They read colors.
    pub sees_colors: bool,
    /// To another room, as soon as they are hurt.
    pub flees: bool,
    /// Flags of their own.
    pub affected: AffectFlags,
    /// Somebody who came before them.
    pub follows: Option<usize>,
    /// Somebody in the same room.
    pub rides: Option<usize>,
    /// Whom they fight already.
    pub fights: Option<usize>,
    /// Effects that they are under already, the oldest first.
    pub under: Vec<(Skill, u8, Change)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub sector: Sector,
    pub is_indoors: bool,
    /// `SKY_*` in structs.h: from 2 on it rains.
    pub sky: u8,
    /// `SUN_*` in structs.h: at 0 it is night.
    pub sun: u8,
    /// Nobody sees anything here, whatever the sun does.
    pub is_dark: bool,
    pub people: Vec<Person>,
}

/// Something that the spell has done, or had done. Persons are numbers.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// All that they read until the next event that is none.
    Reads {
        who: i64,
        text: String,
    },
    Hurt {
        by: i64,
        who: i64,
        points: i64,
        with: i64,
    },
    Noticed {
        who: i64,
        caster: i64,
        spell: i64,
    },
    /// Turns on somebody.
    Attacked {
        who: i64,
        whom: i64,
    },
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub events: Vec<Event>,
    pub people: Vec<After>,
    /// What is left around the caster: of which spell, and on whom it was cast.
    pub charges: Vec<(i64, i64)>,
    pub drawn: u32,
}

/// Somebody afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    /// None if they are dead.
    pub room: Option<i64>,
    pub position: i64,
    pub affected: AffectFlags,
    pub more: MoreAffectFlags,
    pub resistant: Immunities,
    pub immune: Immunities,
    /// For each effect, the newest first: spell, hours, by how much, on what, flags, mana and
    /// caster.
    pub effects: Vec<[i64; 7]>,
}

const DEAD: After = After {
    room: None,
    position: 0,
    affected: AffectFlags(0),
    more: MoreAffectFlags(0),
    resistant: Immunities(0),
    immune: Immunities(0),
    effects: Vec::new(),
};

impl Person {
    pub fn level(&self) -> u8 {
        self.classes.levels.0.into_iter().max().unwrap_or_default()
    }

    fn numbers(&self) -> Numbers {
        Numbers {
            constitution: self.constitution,
            saving_throws: self.saving_throws,
            ..Numbers::default()
        }
    }
}

impl Scene {
    /// Sets all this up in the C++ server, and says against whom the caster may fight.
    pub fn enter(&self, server: &mut Program) -> Vec<bool> {
        let flags = match self.is_indoors {
            true => RoomFlags::default().with(RoomFlags::INDOORS),
            false => RoomFlags::default(),
        };
        let mut all = vec![format!(
            "scene {} {} {} {} {}",
            self.sector as i32,
            flags.0,
            self.sky,
            self.sun,
            u8::from(self.is_dark)
        )];
        for person in &self.people {
            let mut line = format!("person {}", person.place.room().0);
            match (person.is_monster, person.is_god) {
                (true, is_god) => write!(line, " monster {}", u8::from(is_god)).unwrap(),
                (false, is_god) => write!(line, " trust {}", u8::from(is_god)).unwrap(),
            }
            for class in Class::ALL {
                let level = person.classes.levels.of(class);
                if person.classes.set.has(class) {
                    write!(line, " class {} {level}", class as usize).unwrap();
                }
            }
            for (kind, own) in person.saving_throws.iter().enumerate() {
                write!(line, " save {kind} {own}").unwrap();
            }
            let Immunity {
                resistant,
                immune,
                susceptible,
            } = person.immunity;
            for (what, value) in [
                ("constitution", i64::from(person.constitution)),
                ("resists", resistant.0.into()),
                ("immune", immune.0.into()),
                ("susceptible", susceptible.0.into()),
                ("life", person.hit_points.into()),
                ("colors", person.sees_colors.into()),
                ("flees", person.flees.into()),
                ("affected", person.affected.0.cast_signed()),
            ] {
                write!(line, " {what} {value}").unwrap();
            }
            if let Some(leader) = person.follows {
                write!(line, " follows {leader}").unwrap();
            }
            all.push(line);
        }
        for (who, person) in self.people.iter().enumerate() {
            for (spell, hours, Change { on, by, flags }) in &person.under {
                let spell = spell.number();
                all.push(format!("under {who} {spell} {hours} {by} {on} {flags}"));
            }
            for (what, whom) in [("fights", person.fights), ("rides", person.rides)] {
                if let Some(whom) = whom {
                    all.push(format!("{what} {who} {whom}"));
                }
            }
        }
        server.tell_all(&all);
        numbers(&server.ask("may"))
            .iter()
            .map(|may| *may != 0)
            .collect()
    }

    /// The first one lets out a spell in the C++ server.
    pub fn server(&self, server: &mut Program, spell: &Cast) -> (Seen, Vec<String>) {
        self.enter(server);
        server.tell(&format!("seed {}", spell.seed));
        let on = spell.on.map_or(-1, |on| i64::try_from(on).unwrap());
        Seen::read(&server.lines(&format!(
            "spell {} {} {} {on}",
            spell.spell.number(),
            spell.level,
            spell.source as i32,
        )))
    }

    /// The same with `game::spells`. `may_fight` is what the server says of it.
    pub fn ours(&self, spell: &Cast, may_fight: Vec<bool>) -> Seen {
        let mut ours = Ours::new(self, spell.seed, may_fight);
        let working = Working {
            spell: spell.spell,
            level: spell.level,
            source: spell.source,
            caster: ours.ids[0],
            on: spell.on.map(|on| ours.ids[on]),
        };
        let fate = work(&mut ours, working).unwrap_or_else(|missing| panic!("{missing:?}"));
        let is_there = (working.on).is_none_or(|on| ours.world.character(on).is_some());
        assert_eq!(fate == Fate::Lives, is_there);
        ours.seen()
    }
}

/// Which spell goes off, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Cast {
    pub spell: Skill,
    pub level: u8,
    pub source: Source,
    pub on: Option<usize>,
    pub seed: u64,
}

impl Seen {
    /// The second is what the function of the spell said, as it stands there.
    fn read(lines: &[String]) -> (Seen, Vec<String>) {
        let mut said = Vec::new();
        let mut seen = Seen {
            events: Vec::new(),
            people: Vec::new(),
            charges: Vec::new(),
            drawn: 0,
        };
        let text = |hex: &str| {
            let two = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16);
            let bytes = hex.as_bytes().chunks(2).map(|pair| two(pair).unwrap());
            String::from_utf8(bytes.collect()).unwrap()
        };
        for line in lines {
            let (kind, rest) = line.split_once(' ').unwrap();
            let words: Vec<&str> = rest.split(' ').collect();
            let number = |place: usize| words[place].parse::<i64>().unwrap();
            match kind {
                "said" => said.push(text(words[0])),
                "tell" => match (seen.events.last_mut(), number(0), text(words[1])) {
                    (Some(Event::Reads { who, text }), now, more) if *who == now => *text += &more,
                    (_, who, text) => seen.events.push(Event::Reads { who, text }),
                },
                "hurt" => seen.events.push(Event::Hurt {
                    by: number(0),
                    who: number(1),
                    points: number(2),
                    with: number(3),
                }),
                "notices" => seen.events.push(Event::Noticed {
                    who: number(0),
                    caster: number(1),
                    spell: number(2),
                }),
                "attacks" => seen.events.push(Event::Attacked {
                    who: number(0),
                    whom: number(1),
                }),
                "person" if number(0) < 0 => seen.people.push(DEAD),
                "person" => seen.people.push(After {
                    room: Some(number(0)),
                    position: number(1),
                    affected: AffectFlags(words[2].parse().unwrap()),
                    more: MoreAffectFlags(words[3].parse().unwrap()),
                    resistant: Immunities(words[4].parse().unwrap()),
                    immune: Immunities(words[5].parse().unwrap()),
                    effects: numbers(&words[6..].join(" "))
                        .chunks(7)
                        .map(|effect| effect.try_into().unwrap())
                        .collect(),
                }),
                "charge" => seen.charges.push((number(0), number(1))),
                "drawn" => seen.drawn = number(0).try_into().unwrap(),
                _ => panic!("what is {line}?"),
            }
        }
        (seen, said)
    }
}

/// The scene in a [`World`], and what `game::spells` asks of the rest of the game.
struct Ours<'a> {
    scene: &'a Scene,
    world: World,
    ids: Vec<CharacterId>,
    /// What each has read since the last event.
    read: Vec<String>,
    flees: Vec<bool>,
    fights: Vec<bool>,
    may_fight: Vec<bool>,
    random: Seeded,
    events: Vec<Event>,
    charges: Vec<(i64, i64)>,
}

impl<'a> Ours<'a> {
    fn new(scene: &'a Scene, seed: u64, may_fight: Vec<bool>) -> Ours<'a> {
        let mut world = World::new(definitions().clone());
        let room = |world: &World, place: Place| world.find_room(place.room()).unwrap();
        let here = room(&world, Place::Here);
        let here = world.room_mut(here).unwrap();
        here.sector = scene.sector.into();
        if scene.is_indoors {
            here.flags = here.flags.with(RoomFlags::INDOORS);
        }
        let pattern = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let (pattern, _) = world.extract_character(pattern, Things::Go).unwrap();
        let pattern = Newcomer::from(pattern);
        let mut ids: Vec<CharacterId> = Vec::new();
        for person in &scene.people {
            let own_flags = Flags {
                affected: person.affected,
                more: MoreAffectFlags::default(),
                immunity: person.immunity,
            };
            let mut newcomer = pattern.clone();
            let name = format!("person{}", ids.len());
            newcomer.about.name = name.as_str().into();
            newcomer.about.short_description = name.as_str().into();
            newcomer.causes = Causes::new(
                person.numbers(),
                OwnFlags::OfRecord(own_flags),
                Effects::default(),
            );
            let standing = Position::Standing.into();
            // Nobody comes dying: they are wounded here.
            let whole = person.hit_points.max(1);
            newcomer.life = Life::new(whole, standing, 0, person.classes.levels);
            // The world makes monsters by their templates only. No spell here asks which of the two
            // somebody is, but for whether they are immortal.
            let id = world.enter_player(login(&name), newcomer, Player::default());
            let room = room(&world, person.place);
            let _ = world.enter(id, room).unwrap();
            let wound = world.hurt(id, whole - person.hit_points);
            assert!(wound.is_none(), "nobody is dead at the start");
            for (of, hours, change) in &person.under {
                let effect = Effect {
                    of: of.number().try_into().unwrap(),
                    left: (*hours).into(),
                    change: *change,
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                };
                world.effects_mut(id).unwrap().begin(effect);
            }
            if let Some(leader) = person.follows {
                world.follow(id, ids[leader]).unwrap();
                // Whoever follows somebody has left their group, and is in the new one now.
                world.effects_mut(id).unwrap().set(own_flags);
            }
            ids.push(id);
        }
        for (rider, person) in ids.iter().zip(&scene.people) {
            if let Some(mount) = person.rides {
                world.ride(*rider, ids[mount]).unwrap();
            }
        }
        Ours {
            scene,
            world,
            ids,
            read: vec![String::new(); scene.people.len()],
            flees: scene.people.iter().map(|person| person.flees).collect(),
            fights: (scene.people.iter())
                .map(|person| person.fights.is_some())
                .collect(),
            may_fight,
            random: Seeded::new(seed),
            events: Vec::new(),
            charges: Vec::new(),
        }
    }

    fn place(&self, who: CharacterId) -> usize {
        self.ids.iter().position(|id| *id == who).unwrap()
    }

    fn number(&self, who: CharacterId) -> i64 {
        self.place(who).try_into().unwrap()
    }

    fn person(&self, who: CharacterId) -> &Person {
        &self.scene.people[self.place(who)]
    }

    /// Something happens, after all that was read until now.
    fn happens(&mut self, event: Option<Event>) {
        for (who, text) in self.read.iter_mut().enumerate().rev() {
            if !text.is_empty() {
                self.events.push(Event::Reads {
                    who: who.try_into().unwrap(),
                    text: std::mem::take(text),
                });
            }
        }
        self.events.extend(event);
    }

    fn seen(mut self) -> Seen {
        self.happens(None);
        let after = |id: &CharacterId| {
            let Some(character) = self.world.character(*id) else {
                return DEAD;
            };
            let room = self
                .world
                .room_of(*id)
                .and_then(|room| self.world.room(room));
            let effects = character
                .causes()
                .effects()
                .list()
                .iter()
                .map(|(_, effect)| {
                    let (mana, caster) = match effect.lasts {
                        Lasts::Mana { cost, .. } => (cost, effect.caster),
                        _ => (0, effect.caster),
                    };
                    let Change { on, by, flags } = effect.change;
                    [
                        effect.of.into(),
                        effect.left.into(),
                        by,
                        on.into(),
                        flags,
                        mana.into(),
                        caster.map_or(-1, |caster| self.number(caster)),
                    ]
                });
            let flags = self.world.flags_of(*id).unwrap();
            After {
                room: room.map(|room| room.number().0),
                position: character.life().position().number().into(),
                affected: flags.affected,
                more: flags.more,
                resistant: flags.immunity.resistant,
                immune: flags.immunity.immune,
                effects: effects.collect(),
            }
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        Seen {
            people: self.ids.iter().map(after).collect(),
            events: self.events,
            charges: self.charges,
            drawn: self.random.drawn,
        }
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn rank(&self, who: CharacterId) -> Rank {
        let person = self.person(who);
        Rank {
            trust: person.is_god.into(),
            ..Rank::default()
        }
    }

    fn night(&self, room: RoomId) -> bool {
        self.scene.is_dark && Some(room) == self.world.find_room(Place::Here.room())
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Reads
    }

    fn sees_colors(&self, who: CharacterId) -> bool {
        self.person(who).sees_colors
    }

    fn playing(&self) -> Vec<CharacterId> {
        self.ids.iter().rev().copied().collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let who = self.place(who);
        self.read[who] += std::str::from_utf8(text).unwrap();
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody watches, and yet {what:?}");
    }

    fn log(&mut self, text: &[u8]) {
        panic!("{} is in the log", String::from_utf8_lossy(text));
    }
}

impl Magic for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }

    fn classes(&self, who: CharacterId) -> Classes {
        self.person(who).classes
    }

    fn is_raining(&self) -> bool {
        self.scene.sky >= 2
    }

    fn is_night(&self) -> bool {
        self.scene.sun == 0
    }

    fn may_fight(&self, attacker: CharacterId, victim: CharacterId) -> bool {
        assert_eq!(attacker, self.ids[0]);
        self.may_fight[self.place(victim)]
    }

    fn is_fighting(&self, who: CharacterId) -> bool {
        self.fights[self.place(who)]
    }

    fn attacks(&mut self, who: CharacterId, whom: CharacterId) {
        let place = self.place(who);
        if !std::mem::replace(&mut self.fights[place], true) {
            self.happens(Some(Event::Attacked {
                who: self.number(who),
                whom: self.number(whom),
            }));
        }
    }

    fn hurt(&mut self, by: CharacterId, who: CharacterId, points: i32, with: Skill) -> Fate {
        self.happens(Some(Event::Hurt {
            by: self.number(by),
            who: self.number(who),
            points: points.into(),
            with: with.number().into(),
        }));
        if let Some(death) = self.world.hurt(who, points) {
            let corpse = Item::new(ItemNumber::NONE);
            let buried = self.world.bury(death.unrewarded(), corpse);
            assert!(buried.is_some(), "they died twice");
            return Fate::Died;
        }
        let place = self.place(who);
        if std::mem::take(&mut self.flees[place]) {
            let near = self.world.find_room(Place::Near.room()).unwrap();
            let _ = self.world.enter(who, near).unwrap();
        }
        Fate::Lives
    }

    fn leaves_a_charge(&mut self, caster: CharacterId, on: CharacterId, spell: Skill) {
        assert_eq!(caster, self.ids[0]);
        let of = i64::from(spell.number());
        // What is there already stays as it is.
        if self.charges.iter().all(|(there, _)| *there != of) {
            self.charges.push((of, self.number(on)));
        }
    }

    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Skill) {
        self.happens(Some(Event::Noticed {
            who: self.number(monster),
            caster: self.number(caster),
            spell: spell.number().into(),
        }));
    }
}

/// Everything that can make somebody more or less immune against poison.
pub fn against_poison(which: u8) -> Immunity {
    let poison = |is: bool| {
        if is {
            Immunities::POISON
        } else {
            Immunities(0)
        }
    };
    Immunity {
        resistant: poison(which & 1 != 0),
        immune: poison(which & 2 != 0),
        susceptible: poison(which & 4 != 0),
    }
}
