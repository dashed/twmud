//! A spell goes off, or somebody uses a skill, in the C++ server (`drive/spells.c`) and with
//! `game::spells::working` and `game::skills::feats`: who is around, and all that comes of it, from
//! both ends.

use std::fmt::Write;
use std::sync::OnceLock;

use game::class::{Class, Classes};
use game::commands::Actor;
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::random::Random;
use game::save::record::Skill as Learned;
use game::sight::{Rank, View};
use game::skills::feats::use_skill;
use game::skills::{Played, Skill};
use game::slot::Slot;
use game::spells::working::{Fate, Goal, Magic, Source, Working, work};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::{Coded, ItemKind, Sector};
use game::world::flags::{AffectFlags, Immunities, ItemFlags, MoreAffectFlags, RoomFlags};
use game::world::live::{
    Causes, CharacterId, Condition, Conditions, Energy, Item, ItemId, Life, Newcomer, OwnFlags,
};
use game::world::live::{Place as ItemPlace, Player, RoomId, Things, World};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::template::{Definitions, Immunity};
use rules::position::Position;

use crate::drive::{Program, numbers};
use crate::places::{Lowest, MONSTER};
use crate::session::login;
use crate::typed::{somebody, types};
use crate::world::{NOW, Seeded, small};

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
    /// Strength, intelligence, wisdom, dexterity and charisma.
    pub abilities: [i8; 5],
    pub is_undead: bool,
    pub alignment: i32,
    /// How well they know a spell or a skill, in percent.
    pub knows: Vec<(Skill, u8)>,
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
    pub more: MoreAffectFlags,
    pub mana: i16,
    pub moves: i16,
    pub conditions: Conditions,
    /// Standing, or what they do instead. Whoever is wounded lies as their wounds have it, and
    /// whoever fights does that.
    pub position: Position,
    /// A monster of this kind, whose level, numbers and hit points are those that its kind has: see
    /// [`Person::of_kind`]. The world makes no others. Everybody else is a player there.
    pub kind: Option<MonsterNumber>,
    /// Somebody who came before them.
    pub follows: Option<usize>,
    /// Somebody in the same room.
    pub rides: Option<usize>,
    /// Whom they fight already.
    pub fights: Option<usize>,
    /// Effects that they are under already, the oldest first.
    pub under: Vec<(Skill, u8, Change)>,
}

/// Something that somebody has.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// A number in [`Scene::people`].
    pub whose: usize,
    /// Where they wear it. They carry it if there is none.
    pub worn: Option<Slot>,
    pub number: ItemNumber,
    pub kind: ItemKind,
    pub flags: ItemFlags,
    /// The last of its values, which says of food whether it is poisoned.
    pub poison: i32,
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
    pub things: Vec<Thing>,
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
    /// The same, if they still can.
    StruckBack {
        who: i64,
        whom: i64,
    },
    Hates {
        who: i64,
        whom: i64,
    },
    /// Nobody in the room fights them any more, and they fight nobody.
    Peace {
        who: i64,
    },
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub events: Vec<Event>,
    pub people: Vec<After>,
    /// The flags of each thing, and its last value.
    pub things: Vec<(ItemFlags, i64)>,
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
    pub mana: i64,
    /// For so many pulses they get no other command.
    pub waits: i64,
    pub moves: i64,
    pub hit_points: i64,
    /// For each effect, the newest first: spell, hours, by how much, on what, flags, mana,
    /// caster, how much it helps a saving throw against it, and whether it goes by rounds.
    pub effects: Vec<[i64; 9]>,
}

const DEAD: After = After {
    room: None,
    position: 0,
    affected: AffectFlags(0),
    more: MoreAffectFlags(0),
    resistant: Immunities(0),
    immune: Immunities(0),
    mana: 0,
    waits: 0,
    moves: 0,
    hit_points: 0,
    effects: Vec::new(),
};

/// The kinds of monsters that are here, by their levels.
pub const KINDS: [(MonsterNumber, u8); 4] = [
    (MonsterNumber(1), 1),
    (MonsterNumber(2), 20),
    (MonsterNumber(3), 60),
    (MonsterNumber(4), 125),
];

fn kinds() -> &'static Definitions {
    static KNOWN: OnceLock<Definitions> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let kind = |(MonsterNumber(number), level): (MonsterNumber, u8)| {
            format!(
                "#{number}\nbody~\na body~\nA body.\n~\n~\n0 0 0 S\n{level} 20 10 1d1+400 1d2+0\n\
                 10 50\n8 8 0\n"
            )
        };
        small(&KINDS.map(kind).concat())
    })
}

/// `RACE_UNDEAD` in race.h.
const UNDEAD: i16 = 25;

impl Person {
    /// The same, but as a monster of this kind.
    pub fn of_kind(self, kind: MonsterNumber) -> Person {
        let mut world = World::new(kinds().clone());
        let one = world.new_monster(kind, NOW, &mut Lowest).unwrap();
        let numbers = world.numbers_of(one).unwrap();
        let flags = world.flags_of(one).unwrap();
        let life = world.character(one).unwrap().life();
        let traits = world.character(one).unwrap().traits();
        let classes = world.classes_of(one).unwrap();
        Person {
            is_monster: true,
            is_god: false,
            classes,
            constitution: numbers.constitution,
            abilities: [
                numbers.strength.points,
                numbers.intelligence,
                numbers.wisdom,
                numbers.dexterity,
                numbers.charisma,
            ],
            is_undead: traits.race == UNDEAD,
            alignment: traits.alignment,
            knows: Vec::new(),
            immunity: flags.immunity,
            saving_throws: numbers.saving_throws,
            hit_points: life.hit_points(),
            affected: flags.affected.with(self.affected),
            more: flags.more.with(self.more),
            kind: Some(kind),
            ..self
        }
    }

    fn race(&self) -> i16 {
        if self.is_undead { UNDEAD } else { 0 }
    }

    pub fn level(&self) -> u8 {
        self.classes.levels.0.into_iter().max().unwrap_or_default()
    }

    fn numbers(&self) -> Numbers {
        let [strength, intelligence, wisdom, dexterity, charisma] = self.abilities;
        Numbers {
            strength: Strength {
                points: strength,
                percent: 0,
            },
            intelligence,
            wisdom,
            dexterity,
            charisma,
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
                } else if level > 0 {
                    write!(line, " level {} {level}", class as usize).unwrap();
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
                ("strength", person.abilities[0].into()),
                ("intelligence", person.abilities[1].into()),
                ("wisdom", person.abilities[2].into()),
                ("dexterity", person.abilities[3].into()),
                ("charisma", person.abilities[4].into()),
                ("race", person.race().into()),
                ("alignment", person.alignment.into()),
                ("resists", resistant.0.into()),
                ("immune", immune.0.into()),
                ("susceptible", susceptible.0.into()),
                ("life", person.hit_points.into()),
                ("colors", person.sees_colors.into()),
                ("flees", person.flees.into()),
                ("affected", person.affected.0.cast_signed()),
                ("more", person.more.0.cast_signed()),
                ("mana", person.mana.into()),
                ("moves", person.moves.into()),
                ("position", person.position as i64),
            ] {
                write!(line, " {what} {value}").unwrap();
            }
            let [drunk, full, quenched] = [Condition::Drunk, Condition::Full, Condition::Quenched]
                .map(|which| person.conditions.of(which));
            write!(line, " conditions {drunk} {full} {quenched}").unwrap();
            for (spell, percent) in &person.knows {
                write!(line, " knows {} {percent}", spell.number()).unwrap();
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
        for thing in &self.things {
            let Thing {
                whose,
                worn,
                number,
                kind,
                flags,
                poison,
            } = thing;
            let place = worn.map_or(-1, |slot| slot.number() as i64);
            all.push(format!(
                "thing {whose} {place} {} {} {} {poison}",
                number.0, *kind as i32, flags.0
            ));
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
        let place = |place: usize| i64::try_from(place).unwrap();
        let (who, what) = match spell.on {
            Some(On::Person(who)) => (place(who), -1),
            Some(On::Thing(what)) => (-1, place(what)),
            None => (-1, -1),
        };
        Seen::read(&server.lines(&format!(
            "spell {} {} {} {who} {what}",
            spell.spell.number(),
            spell.level,
            spell.source as i32,
        )))
    }

    /// The first one types a line in the C++ server.
    pub fn server_reads(&self, server: &mut Program, line: &str, seed: u64) -> (Seen, Vec<String>) {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        Seen::read(&server.lines(&format!("types {line}")))
    }

    /// The same with `game::commands` and `game::skills`.
    pub fn ours_reads(&self, line: &str, seed: u64, may_fight: Vec<bool>) -> Seen {
        let mut ours = Ours::new(self, seed, may_fight);
        let me = ours.ids[0];
        let world = &ours.world;
        let is = world.character(me).unwrap();
        let flags = world.flags_of(me).unwrap().affected;
        let actor = Actor {
            hidden: flags.has(AffectFlags::HIDE) && !is_a_chameleon(world, me),
            paralysed: flags.has(AffectFlags::PARALYSIS),
            ..somebody(
                self.people[0].is_monster,
                is.life().position().known().unwrap(),
                is.life().level(),
                self.people[0].is_god.into(),
            )
        };
        types(&mut ours, actor, me, line, Ours::come_out, |ours, call| {
            use_skill(ours, call).unwrap_or_else(|missing| panic!("{missing:?}"));
        });
        ours.seen()
    }

    /// The same with `game::spells`. `may_fight` is what the server says of it.
    pub fn ours(&self, spell: &Cast, may_fight: Vec<bool>) -> Seen {
        let mut ours = Ours::new(self, spell.seed, may_fight);
        let working = Working {
            spell: spell.spell,
            level: spell.level,
            source: spell.source,
            caster: ours.ids[0],
            on: spell.on.map(|on| match on {
                On::Person(who) => Goal::Somebody(ours.ids[who]),
                On::Thing(what) => Goal::Something(ours.things[what]),
            }),
        };
        let fate = work(&mut ours, working).unwrap_or_else(|missing| panic!("{missing:?}"));
        let is_there = match working.on {
            Some(Goal::Somebody(who)) => ours.world.character(who).is_some(),
            Some(Goal::Something(_)) | None => true,
        };
        assert_eq!(fate == Fate::Lives, is_there);
        ours.seen()
    }
}

/// What it is for: a number in [`Scene::people`] or [`Scene::things`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Person(usize),
    Thing(usize),
}

/// Which spell goes off, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Cast {
    pub spell: Skill,
    pub level: u8,
    pub source: Source,
    pub on: Option<On>,
    pub seed: u64,
}

/// What the server shows to somebody undead after it has killed them, and to those around if they
/// did it themselves. Nobody reads it.
const LATE: [&str; 3] = [
    "$n is hit with a bolt from your deity!",
    "$Cg$n calls upon the gods, and they answer!",
    "$CgThe hand of $CYGOD $Cgreaches out and strikes you!",
];

impl Seen {
    /// The second is what the function of the spell said, as it stands there.
    fn read(lines: &[String]) -> (Seen, Vec<String>) {
        let mut said = Vec::new();
        let mut seen = Seen {
            events: Vec::new(),
            people: Vec::new(),
            things: Vec::new(),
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
                "late" => {
                    let text = text(words[0]);
                    assert!(
                        LATE.contains(&text.as_str()),
                        "{text} is about somebody dead"
                    );
                }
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
                "strikes" => seen.events.push(Event::StruckBack {
                    who: number(0),
                    whom: number(1),
                }),
                "hates" => seen.events.push(Event::Hates {
                    who: number(0),
                    whom: number(1),
                }),
                "peace" => seen.events.push(Event::Peace { who: number(0) }),
                "thing" => {
                    let flags = ItemFlags(words[0].parse().unwrap());
                    seen.things.push((flags, number(1)));
                }
                "person" if number(0) < 0 => seen.people.push(DEAD),
                "person" => seen.people.push(After {
                    room: Some(number(0)),
                    position: number(1),
                    affected: AffectFlags(words[2].parse().unwrap()),
                    more: MoreAffectFlags(words[3].parse().unwrap()),
                    resistant: Immunities(words[4].parse().unwrap()),
                    immune: Immunities(words[5].parse().unwrap()),
                    mana: number(6),
                    waits: number(7),
                    moves: number(8),
                    hit_points: number(9),
                    effects: numbers(&words[10..].join(" "))
                        .chunks(9)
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
    things: Vec<ItemId>,
    /// What each has read since the last event.
    read: Vec<String>,
    flees: Vec<bool>,
    waits: Vec<i64>,
    may_fight: Vec<bool>,
    random: Seeded,
    events: Vec<Event>,
    charges: Vec<(i64, i64)>,
}

impl<'a> Ours<'a> {
    fn new(scene: &'a Scene, seed: u64, may_fight: Vec<bool>) -> Ours<'a> {
        let mut world = World::new(kinds().clone());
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
            let flags = Flags {
                affected: person.affected,
                more: person.more,
                immunity: person.immunity,
            };
            let mut newcomer = pattern.clone();
            let name = format!("person{}", ids.len());
            newcomer.about.short_description = name.as_str().into();
            newcomer.causes = Causes::new(person.numbers(), OwnFlags::OfRace, Effects::default());
            let position = person.position.into();
            // Nobody comes dying: they are wounded here.
            let whole = person.hit_points.max(1);
            newcomer.life = Life::new(whole, position, 0, person.classes.levels);
            newcomer.conditions = person.conditions;
            newcomer.energy = Energy::new(person.mana, person.moves);
            newcomer.traits.race = person.race();
            newcomer.traits.alignment = person.alignment;
            let id = match person.kind {
                None => {
                    let mut player = Player::default();
                    player.learned.classes = person.classes.set.0;
                    let mut skills = Vec::new();
                    for (spell, percent) in &person.knows {
                        let place = usize::from(spell.number());
                        skills.resize(skills.len().max(place + 1), Learned::default());
                        skills[place].learned = *percent;
                    }
                    player.learned.skills = skills.into_iter().collect();
                    world.enter_player(login(&name), newcomer, player)
                }
                Some(kind) => {
                    let id = world.new_monster(kind, NOW, &mut Lowest).unwrap();
                    *world.about_mut(id).unwrap() = newcomer.about;
                    let made = *world.character(id).unwrap().energy();
                    world.pay_mana(id, i32::from(made.mana()) - i32::from(person.mana));
                    world.pay_movement(id, i32::from(made.movement()) - i32::from(person.moves));
                    id
                }
            };
            // As in the server, nothing gives them these: the first effect that gives the same takes
            // it with it when it ends.
            world.effects_mut(id).unwrap().set(flags);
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
                world.effects_mut(id).unwrap().set(flags);
            }
            ids.push(id);
        }
        for (who, person) in ids.iter().zip(&scene.people) {
            if let Some(mount) = person.rides {
                world.ride(*who, ids[mount]).unwrap();
            }
            if let Some(whom) = person.fights {
                let _ = world.start_fight(*who, ids[whom]);
            }
        }
        let mut things = Vec::new();
        for thing in &scene.things {
            let name = format!("thing{}", things.len());
            let whose = ids[thing.whose];
            let place = match thing.worn {
                Some(slot) => ItemPlace::Worn(whose, slot),
                None => ItemPlace::Carried(whose),
            };
            let id = world.add_item(Item::new(thing.number), place).unwrap();
            let about = world.item_mut(id).unwrap();
            about.name = name.as_str().into();
            about.short_description = name.as_str().into();
            about.kind = thing.kind.into();
            about.flags = thing.flags;
            about.values[3] = thing.poison;
            things.push(id);
        }
        Ours {
            scene,
            world,
            ids,
            things,
            read: vec![String::new(); scene.people.len()],
            flees: scene.people.iter().map(|person| person.flees).collect(),
            waits: vec![0; scene.people.len()],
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
                        effect.bonus.into(),
                        matches!(effect.lasts, Lasts::Rounds).into(),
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
                mana: character.energy().mana().into(),
                waits: self.waits[self.place(*id)],
                moves: character.energy().movement().into(),
                hit_points: character.life().hit_points().into(),
                effects: effects.collect(),
            }
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        let thing = |id: &ItemId| {
            let item = self.world.item(*id).unwrap();
            (item.flags, item.values[3].into())
        };
        Seen {
            things: self.things.iter().map(thing).collect(),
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

/// Nothing betrays them while they hide: the skin of a chameleon.
fn is_a_chameleon(world: &World, who: CharacterId) -> bool {
    let effects = world.character(who).unwrap().causes().effects();
    effects.any_of(Skill::ChameleonSkin.number() as i16)
}

impl Played for Ours<'_> {
    fn player(&self) -> CharacterId {
        self.ids[0]
    }

    fn is_a_gods(&self) -> bool {
        false
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Magic for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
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

    fn attacks(&mut self, who: CharacterId, whom: CharacterId) {
        if self.world.opponent(who).is_none() {
            // Whether it comes to it is for the fight: nobody fights themselves, or while they die.
            let _ = self.world.start_fight(who, whom);
            self.happens(Some(Event::Attacked {
                who: self.number(who),
                whom: self.number(whom),
            }));
        }
    }

    fn strikes_back(&mut self, who: CharacterId, whom: CharacterId) {
        self.happens(Some(Event::StruckBack {
            who: self.number(who),
            whom: self.number(whom),
        }));
        let position = self.world.character(who).unwrap().life().position();
        let is_able = position.number() > Coded::from(Position::Stunned).number();
        if is_able && self.world.attackers(whom).count() < 6 {
            let _ = self.world.start_fight(who, whom);
        }
    }

    fn leaves_the_fight(&mut self, who: CharacterId) {
        self.happens(Some(Event::Peace {
            who: self.number(who),
        }));
        let room = self.world.room_of(who);
        let others: Vec<_> = self.world.attackers(who).collect();
        for other in others {
            if self.world.room_of(other) == room {
                self.world.stop_fight(other);
            }
        }
        self.world.stop_fight(who);
    }

    fn hates(&mut self, who: CharacterId, whom: CharacterId) {
        self.happens(Some(Event::Hates {
            who: self.number(who),
            whom: self.number(whom),
        }));
    }

    fn waits(&mut self, who: CharacterId, pulses: u8) {
        // Nobody here is under a charm.
        let place = self.place(who);
        if !self.scene.people[place].is_god {
            self.waits[place] = pulses.into();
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
