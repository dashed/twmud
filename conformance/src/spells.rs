//! A spell goes off, or somebody uses a skill, in the C++ server (`drive/spells.c`) and with
//! `game::spells::working` and `game::skills::feats`: who is around, and all that comes of it, from
//! both ends.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use game::calendar::UnixTime;
use game::channels::Listening;
use game::class::{Class, Classes};
use game::commands::Actor;
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Form, Hands, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::effects::texts;
use game::fight::{Blow, Breaks, Means, Power, Strikes};
use game::learning;
use game::monsters::Procedure;
use game::monsters::abilities::{self, goes_off};
use game::monsters::procedures;
use game::peace::Peace;
use game::pulse::Heart;
use game::random::{Chances, Random};
use game::recovery;
use game::save::record::Skill as Learned;
use game::sight::View;
use game::skills::feats::use_skill;
use game::skills::{Known, Played, Skill};
use game::slot::Slot;
use game::spells::use_magic;
use game::spells::working::{Fate, Goal, Magic, NotHere, Source, Working, work};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::{Coded, ItemKind, Sector, Sex};
use game::world::flags::{
    AffectFlags, Immunities, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::live::money::{Outside, Purse};
use game::world::live::{
    Causes, CharacterId, Condition, Conditions, Death, Duels, Energy, Gone, Here, Item, ItemId,
    Kind, Life, Money, Monster, OwnFlags,
};
use game::world::live::{Place as ItemPlace, Player, RoomId, Things, Unbound, World};
use game::world::making;
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::template::{Definitions, Effect as Property, Immunity, MOST_EFFECTS};
use rules::position::Position;

use crate::drive::{Program, numbers};
use crate::effects::rust::timer_of;
use crate::land::strike;
use crate::places::{Lowest, MONSTER, NO_SKILL, bind, blank};
use crate::repo;
use crate::session::login;
use crate::shapes::in_shape;
use crate::typed::{somebody, types};
use crate::waits::Waits;
use crate::world::{NOW, Seeded, small_with};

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

/// Who somebody is, in the server and in the world of `game`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Player,
    /// A monster with numbers that no kind has.
    Monster,
    /// A monster of this kind, whose level, numbers and hit points are those that its kind has: see
    /// [`Person::of_kind`].
    OfKind(MonsterNumber),
    /// A player in the shape of such a monster: see [`Person::in_shape_of`].
    ShapeOf(MonsterNumber),
}

/// What befalls whoever hurts somebody, as the shields of [`game::fight`] have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shield {
    None,
    /// For two rounds they cannot do anything.
    Rocks,
    /// It is the end of them.
    Kills,
}

/// How hard somebody strikes: the dice of their bare hands, and what is added with any weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BareHands {
    pub dice: i8,
    pub sides: i8,
    pub bonus: i16,
}

/// Those of the bare hands of a player.
pub const BARE: BareHands = BareHands {
    dice: 1,
    sides: 2,
    bonus: 0,
};

/// What somebody can have of hit points, mana and movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Most {
    pub hit_points: i32,
    pub mana: i16,
    pub moves: i16,
}

/// Somebody who is around. The first of them lets out the spell.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub place: Place,
    pub body: Body,
    /// Nobody is connected to them: a player who has lost their link, or a monster like any other.
    pub is_away: bool,
    pub is_god: bool,
    pub classes: Classes,
    pub constitution: i8,
    /// Strength, intelligence, wisdom, dexterity and charisma.
    pub abilities: [i8; 5],
    /// `RACE_*` in race.h.
    pub race: i16,
    pub alignment: i32,
    /// How well they know a spell or a skill, in percent. A monster that knows none has no list of
    /// them in the C++ server, like nearly all monsters there.
    pub knows: Vec<(Skill, u8)>,
    pub immunity: Immunity,
    /// Added to each of the five saving throws.
    pub saving_throws: [i16; 5],
    /// Below 1 they lie as their wounds have it.
    pub hit_points: i32,
    /// What they can have, before their age and what else counts.
    pub most: Most,
    pub experience: i64,
    pub sex: Sex,
    /// They read colors.
    pub sees_colors: bool,
    /// They are known to kill players.
    pub kills: bool,
    /// To another room, as soon as they are hurt.
    pub flees: bool,
    /// What befalls whoever hurts them first.
    pub shield: Shield,
    pub hands: BareHands,
    /// Whoever kills them dies first, of their last wish.
    pub avenged: bool,
    /// In hand.
    pub gold: u32,
    /// Flags of their own.
    pub affected: AffectFlags,
    pub more: MoreAffectFlags,
    pub mana: i16,
    pub moves: i16,
    pub conditions: Conditions,
    /// Standing, or what they do instead. Whoever is wounded lies as their wounds have it, and
    /// whoever fights does that.
    pub position: Position,
    /// Somebody who came before them.
    pub follows: Option<usize>,
    /// Somebody in the same room.
    pub rides: Option<usize>,
    /// Whom they fight already.
    pub fights: Option<usize>,
    /// How they sit or rest since then.
    pub falls: Option<Position>,
    /// Effects that they are under already, the oldest first.
    pub under: Vec<(Skill, u8, Change)>,
    /// And then what they have made of their own body, for as long as they have the mana.
    pub grown: Vec<Grown>,
}

/// What a shifter has made of their body, by this skill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grown {
    pub skill: Skill,
    pub change: Change,
    /// What it costs each hour.
    pub mana: i8,
    /// What their hands are, if the skill is for that.
    pub hands: Option<Hands>,
}

/// Where something is. Persons and things are numbers in [`Scene::people`] and [`Scene::things`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Carried(usize),
    Worn(usize, Slot),
    OnTheFloor(Place),
    /// In a thing that came before it.
    Inside(usize),
}

/// Something that is around.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub at: At,
    /// One of [`Kinds::Some`], or [`ItemNumber::NONE`] for what no file describes.
    pub number: ItemNumber,
    pub flags: ItemFlags,
    pub values: [i32; 4],
    pub effects: [Property; MOST_EFFECTS],
}

impl Thing {
    /// Like all of its kind. What somebody wears here does nothing for them, and gives no light.
    pub fn new(at: At, number: ItemNumber) -> Thing {
        let mut thing = Thing {
            at,
            number,
            flags: ItemFlags::default(),
            values: [0; 4],
            effects: [Property::default(); MOST_EFFECTS],
        };
        let is_worn = matches!(at, At::Worn(..));
        if let Some(kind) = Kinds::Some.known().items.find(number).filter(|_| !is_worn) {
            thing.flags = kind.flags;
            thing.values = kind.values;
            for (place, effect) in thing.effects.iter_mut().zip(&kind.effects) {
                *place = *effect;
            }
        }
        thing
    }
}

/// Which kinds of items the game knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kinds {
    /// Only the first of the shipped file.
    None,
    /// Some of each kind of the shipped file, with all that spells make or ask for. The server knows
    /// the others as well.
    Some,
    /// All of the shipped file.
    All,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub sector: Sector,
    /// Of the room where the spell goes off.
    pub flags: RoomFlags,
    /// `SKY_*` in structs.h: from 2 on it rains.
    pub sky: u8,
    /// `SUN_*` in structs.h: at 0 it is night.
    pub sun: u8,
    /// Nobody sees anything here, whatever the sun does.
    pub is_dark: bool,
    pub people: Vec<Person>,
    pub things: Vec<Thing>,
    pub kinds: Kinds,
}

/// Something that the spell has done, or had done. Persons are numbers.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// All that they read until the next event that is none.
    Reads {
        who: i64,
        text: String,
    },
    /// Those who run the server read it.
    Logged(String),
    Hurt {
        by: i64,
        who: i64,
        points: i64,
        with: i64,
    },
    /// Strikes somebody, who may not be hit: with this skill, or with none at -1.
    Struck {
        by: i64,
        who: i64,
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
    /// The file of a player is written.
    Saved {
        who: i64,
    },
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub events: Vec<Event>,
    pub people: Vec<After>,
    /// All in the game, the oldest first.
    pub things: Vec<ThingAfter>,
    /// How many are in the game who were not there before.
    pub newcomers: i64,
    /// What is left around the caster, the newest first: of which spell, and on whom it was cast.
    pub charges: Vec<(i64, i64)>,
    /// What the players know who are still there: who, which skill, and how well in percent.
    pub known: Vec<[i64; 3]>,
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
    pub experience: i64,
    pub alignment: i64,
    /// Drunk, full and quenched.
    pub conditions: [i64; 3],
    /// A monster that goes anywhere, as one does that has been sent to hunt somebody.
    pub roams: bool,
    pub gold: i64,
    /// For each effect, the newest first: spell, hours, by how much, on what, flags, mana,
    /// caster, how much it helps a saving throw against it, whether it goes by rounds, whether more
    /// has to be done at its end, and how bare hands strike by it.
    pub effects: Vec<[i64; 11]>,
}

/// Something afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct ThingAfter {
    /// Where, as `drive/spells.c` says it, and whose, or in which room or thing.
    pub at: [i64; 2],
    /// How many other things their owner comes to first in the inventory.
    pub behind: i64,
    pub number: i64,
    pub kind: i64,
    pub flags: ItemFlags,
    pub values: Vec<i64>,
    pub beat: i64,
    /// For each of five places what it changes, and by how much.
    pub effects: Vec<[i64; 2]>,
}

/// Nowhere, or left by somebody who is dead.
pub const LOST: [i64; 2] = [-4, -1];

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
    experience: 0,
    alignment: 0,
    conditions: [0; 3],
    roams: false,
    gold: 0,
    effects: Vec::new(),
};

/// The kinds of monsters that are here, by their levels and their race. The devils attack whomever they meet.
pub const KINDS: [(MonsterNumber, u8, i16); 4] = [
    (MonsterNumber(1), 1, 0),
    (MonsterNumber(2), 20, DRAGON),
    (MonsterNumber(3), 60, PLANAR),
    (MonsterNumber(4), 125, 0),
];

/// The kinds of guards whom others call are here besides: two of Sanctuary, and two of the sultan.
pub const FELLOWS: [MonsterNumber; 4] = [
    MonsterNumber(3060),
    MonsterNumber(3069),
    MonsterNumber(3661),
    MonsterNumber(3682),
];

// Of race.h. A dragon has no hands. A devil has, and is not built like people.
const PLANAR: i16 = 18;
const DRAGON: i16 = 24;
pub const UNDEAD: i16 = 25;

/// The file that both servers have the kinds of items from.
fn items_file() -> PathBuf {
    repo().join("lib/tinyworld.obj")
}

/// This program, which is `drive/spells.c`, with all kinds of items and monsters that there are.
pub fn start(program: &Path) -> Program {
    let monsters = repo().join("lib/tinyworld.mob");
    Program::start(Command::new(program).arg(items_file()).arg(monsters))
}

/// A corpse that lies about in the shipped world.
pub const CORPSE: ItemNumber = ItemNumber(6049);

/// The kinds of items that a spell makes, or asks for, and that corpse.
const WANTED: [i32; 21] = [
    CORPSE.0, 20, 3022, 3032, 3042, 3050, 3052, 4052, 6013, 18950, 18951, 32311, 32312, 32313,
    32314, 32315, 32316, 6705, 6720, 6722, 6778,
];

/// How many of each kind of the shipped file are among [`Kinds::Some`].
const OF_EACH: usize = 6;

impl Kinds {
    /// All that the game knows then.
    pub fn known(self) -> &'static Definitions {
        static KNOWN: [OnceLock<Definitions>; 3] = [const { OnceLock::new() }; 3];
        KNOWN[self as usize].get_or_init(|| self.load())
    }

    fn load(self) -> Definitions {
        let file = fs::read_to_string(items_file()).unwrap();
        // Each entry begins with # and its number. The file has nothing behind the last one.
        let starts = file.match_indices("\n#").map(|(at, _)| at + 1);
        let ends: Vec<usize> = (iter::once(0).chain(starts)).chain([file.len()]).collect();
        let entries = ends.windows(2).map(|ends| &file[ends[0]..ends[1]]);
        match self {
            // No server starts without any.
            Kinds::None => with_items(entries.clone().next().unwrap()),
            Kinds::All => with_items(&file),
            Kinds::Some => {
                let mut left = BTreeMap::new();
                let is_among = |entry: &&str| {
                    let number = entry[1..].lines().next().unwrap().trim().parse().unwrap();
                    let kind = Kinds::All.known().items.find(ItemNumber(number));
                    let left = left.entry(kind.unwrap().kind.number()).or_insert(OF_EACH);
                    let is_one = *left > 0;
                    *left = left.saturating_sub(1);
                    is_one || WANTED.contains(&number)
                };
                with_items(&entries.filter(is_among).collect::<String>())
            }
        }
    }
}

fn with_items(items: &str) -> Definitions {
    let kind = |(MonsterNumber(number), level, race): (MonsterNumber, u8, i16)| {
        let ways = match race {
            PLANAR => MonsterFlags::AGGRESSIVE.0,
            _ => 0,
        };
        format!(
            "#{number}\nbody~\na body~\nA body.\n~\n~\n{ways} 0 0 S\n{level} 20 10 1d1+400 1d2+0\n\
                 -1 10 50 {race}\n8 8 0\n"
        )
    };
    let fellows = FELLOWS.map(|fellow| kind((fellow, 30, 0)));
    small_with(&(KINDS.map(kind).concat() + &fellows.concat()), items)
}

impl Person {
    /// The same, but as a monster of this kind.
    pub fn of_kind(self, kind: MonsterNumber) -> Person {
        let mut world = World::new(Kinds::None.known().clone());
        let one = world.new_monster(kind, NOW, &mut Lowest).unwrap();
        let numbers = world.numbers_of(one).unwrap();
        let flags = world.flags_of(one).unwrap();
        let life = world.character(one).unwrap().life();
        let traits = world.character(one).unwrap().traits();
        let classes = world.classes_of(one).unwrap();
        let conditions = *world.character(one).unwrap().conditions();
        Person {
            body: Body::OfKind(kind),
            is_away: false,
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
            race: traits.race,
            alignment: traits.alignment,
            immunity: flags.immunity,
            saving_throws: numbers.saving_throws,
            hit_points: life.hit_points(),
            conditions,
            most: Most {
                hit_points: numbers.most_hit_points,
                mana: numbers.more_mana,
                moves: numbers.more_movement,
            },
            experience: life.experience(),
            sex: Coded::<Sex>::from_number(numbers.sex).known().unwrap(),
            affected: flags.affected.with(self.affected),
            more: flags.more.with(self.more),
            hands: BareHands {
                dice: numbers.dice,
                sides: numbers.sides,
                bonus: numbers.damage_bonus,
            },
            ..self
        }
    }

    /// The same, in the shape of such a monster: it has the classes, the skills, the alignment, the
    /// strength and the hunger of its player. Their rank stays with the own body.
    pub fn in_shape_of(self, kind: MonsterNumber) -> Person {
        let own = self.clone();
        Person {
            body: Body::ShapeOf(kind),
            is_away: own.is_away,
            classes: own.classes,
            alignment: own.alignment,
            conditions: own.conditions,
            ..self.of_kind(kind)
        }
    }

    /// A monster that knows nothing at all.
    pub fn is_untaught(&self) -> bool {
        self.is_monster() && self.knows.iter().all(|(_, percent)| *percent == 0)
    }

    /// Nobody plays them.
    pub fn is_monster(&self) -> bool {
        matches!(self.body, Body::Monster | Body::OfKind(_))
    }

    pub fn is_shape(&self) -> bool {
        matches!(self.body, Body::ShapeOf(_))
    }

    pub fn level(&self) -> u8 {
        self.classes.levels.0.into_iter().max().unwrap_or_default()
    }

    /// They have this class besides, at this level. So they are a player: no monster has a class.
    pub fn is_also(&mut self, class: Class, level: u8) {
        self.body = match self.body {
            Body::Monster => Body::Player,
            Body::OfKind(kind) => Body::ShapeOf(kind),
            of_a_player => of_a_player,
        };
        self.classes.set.0 |= 1 << class as u16;
        self.classes.levels.0[class as usize] = level;
    }

    /// The procedure of a monster gives it this class, at its own level.
    pub fn takes_up(&mut self, class: Class) {
        assert!(self.is_monster(), "a player has a level in each class");
        let level = self.level();
        self.classes.set.0 |= 1 << class as u16;
        self.classes.levels.0[class as usize] = level;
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
            dice: self.hands.dice,
            sides: self.hands.sides,
            damage_bonus: self.hands.bonus,
            most_hit_points: self.most.hit_points,
            more_mana: self.most.mana,
            more_movement: self.most.moves,
            sex: Coded::from(self.sex).number(),
            ..Numbers::default()
        }
    }
}

impl Scene {
    /// Sets all this up in the C++ server.
    pub fn enter(&self, server: &mut Program) {
        let mut all = vec![format!(
            "scene {} {} {} {} {}",
            self.sector as i32,
            self.flags.0,
            self.sky,
            self.sun,
            u8::from(self.is_dark)
        )];
        for person in &self.people {
            let mut line = format!("person {}", person.place.room().0);
            match (person.is_monster(), person.is_god) {
                (true, is_god) => write!(line, " monster {}", u8::from(is_god)).unwrap(),
                (false, is_god) => write!(line, " trust {}", u8::from(is_god)).unwrap(),
            }
            if person.is_shape() {
                line += " shape";
            }
            if let Body::OfKind(kind) = person.body
                && FELLOWS.contains(&kind)
            {
                write!(line, " kind {}", kind.0).unwrap();
            }
            for class in Class::ALL {
                let level = person.classes.levels.of(class);
                if person.classes.set.has(class) {
                    write!(line, " class {} {level}", class as usize).unwrap();
                } else if level > 0 {
                    write!(line, " level {} {level}", class as usize).unwrap();
                }
            }
            let Most {
                hit_points,
                mana,
                moves,
            } = person.most;
            write!(line, " most {hit_points} {mana} {moves}").unwrap();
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
                ("race", person.race.into()),
                ("alignment", person.alignment.into()),
                ("resists", resistant.0.into()),
                ("immune", immune.0.into()),
                ("susceptible", susceptible.0.into()),
                ("life", person.hit_points.into()),
                ("experience", person.experience),
                ("sex", person.sex as i64),
                ("colors", person.sees_colors.into()),
                ("kills", person.kills.into()),
                ("flees", person.flees.into()),
                ("shield", person.shield as i64),
                ("dice", person.hands.dice.into()),
                ("sides", person.hands.sides.into()),
                ("bonus", person.hands.bonus.into()),
                ("avenged", person.avenged.into()),
                ("gold", person.gold.into()),
                ("away", person.is_away.into()),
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
            if person.is_untaught() {
                line += " untaught 1";
            } else {
                for (spell, percent) in &person.knows {
                    write!(line, " knows {} {percent}", spell.number()).unwrap();
                }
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
            for grown in &person.grown {
                let Change { on, by, flags } = grown.change;
                let (skill, mana) = (grown.skill.number(), grown.mana);
                let hands = grown.hands.map_or(0, strike);
                all.push(format!(
                    "grown {who} {skill} {by} {on} {flags} {mana} {hands}"
                ));
            }
            for (what, whom) in [("fights", person.fights), ("rides", person.rides)] {
                if let Some(whom) = whom {
                    all.push(format!("{what} {who} {whom}"));
                }
            }
            if let Some(position) = person.falls {
                all.push(format!("falls {who} {}", position as i64));
            }
        }
        for thing in &self.things {
            let (place, whose) = match thing.at {
                At::Worn(who, slot) => (slot.number() as i64, who as i64),
                At::Carried(who) => (-1, who as i64),
                At::OnTheFloor(place) => (-2, place.room().0),
                At::Inside(what) => (-3, what as i64),
            };
            let mut line = format!("thing {place} {whose} {} {}", thing.number.0, thing.flags.0);
            for value in thing.values {
                write!(line, " {value}").unwrap();
            }
            for Property { on, by } in thing.effects {
                write!(line, " {on} {by}").unwrap();
            }
            all.push(line);
            if let At::Worn(who, slot) = thing.at
                && self.people[who].is_monster()
            {
                all.push(format!("arms {who} {}", slot.number()));
            }
        }
        all.push(format!("unknown {}", u8::from(self.kinds == Kinds::None)));
        server.tell_all(&all);
    }

    /// The first one lets out a spell in the C++ server.
    pub fn server(&self, server: &mut Program, spell: &Cast) -> (Seen, Vec<String>) {
        self.enter(server);
        server.tell(&format!("seed {}", spell.seed));
        let place = |place: usize| i64::try_from(place).unwrap();
        let (who, what, words) = match &spell.on {
            Some(On::Person(who)) => (place(*who), -1, ""),
            Some(On::Thing(what)) => (-1, place(*what), ""),
            Some(On::Words(words)) => (-1, -2, words.as_str()),
            None => (-1, -1, ""),
        };
        Seen::read(&server.lines(&format!(
            "spell {} {} {} {who} {what} {words}",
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

    /// The hour of what a skill has made of the first one is over in the C++ server.
    pub fn server_passes(&self, server: &mut Program, skill: Skill) -> Seen {
        self.enter(server);
        let (seen, _) = Seen::read(&server.lines(&format!("passes {}", skill.number())));
        seen
    }

    /// The same with `game::world`.
    pub fn ours_passes(&self, skill: Skill) -> Seen {
        let mut ours = Ours::new(self, 0);
        let me = ours.ids[0];
        let effects = ours.world.character(me).unwrap().causes().effects();
        let mut of_it = (effects.list().iter())
            .filter(|(_, effect)| usize::try_from(effect.of) == Ok(skill.number().into()));
        let id = of_it.next().expect("they are under it").0;
        let timer = timer_of(me, id, &mut Heart::start(NOW), &mut ours.world);
        let timer = timer.expect("each effect has one");
        if let Some(ended) = ours.world.effect_is_due(timer, |_, _| unreachable!()) {
            texts::tell(&mut ours, me, &ended);
        }
        ours.seen()
    }

    /// The same with `game::commands`, `game::spells` and `game::skills`.
    pub fn ours_reads(&self, line: &str, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        let me = ours.ids[0];
        let world = &ours.world;
        let is = world.character(me).unwrap();
        let flags = world.flags_of(me).unwrap().affected;
        let actor = Actor {
            hidden: flags.has(AffectFlags::HIDE) && !is_a_chameleon(world, me),
            paralysed: flags.has(AffectFlags::PARALYSIS),
            ..somebody(
                is.life().position().known().unwrap(),
                is.life().level(),
                self.people[0].is_god.into(),
            )
        };
        types(&mut ours, actor, me, line, Ours::come_out, |ours, call| {
            if !use_magic(ours, &call) {
                use_skill(ours, call).unwrap_or_else(|missing| panic!("{missing:?}"));
            }
        });
        ours.seen()
    }

    /// The first one, who is a monster, does this for another one in the C++ server, as the engine of the
    /// procedures has it once it has chosen that.
    pub fn server_goes(
        &self,
        server: &mut Program,
        what: Skill,
        whom: usize,
        seed: u64,
    ) -> (Seen, Vec<String>) {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        Seen::read(&server.lines(&format!("goes {} {whom}", what.number())))
    }

    /// The same with `game::monsters`.
    pub fn ours_goes(&self, what: Skill, whom: usize, seed: u64) -> Result<Seen, NotHere> {
        let mut ours = Ours::new(self, seed);
        let whom = ours.ids[whom];
        goes_off(&mut ours, what, whom)?;
        Ok(ours.seen())
    }

    /// The first one, who is a monster or a player in the shape of one, has the turn that the procedure of
    /// this kind has in the C++ server. Whether that is all of its turn comes second.
    pub fn server_turns(
        &self,
        server: &mut Program,
        MonsterNumber(kind): MonsterNumber,
        seed: u64,
    ) -> (Seen, bool) {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        let lines = server.lines(&format!("turns {kind}"));
        let (last, lines) = lines.split_last().expect("an answer");
        let is_all = match last.as_str() {
            "all 1" => true,
            "all 0" => false,
            _ => panic!("what is {last}?"),
        };
        (Seen::read(lines).0, is_all)
    }

    /// The same with `game::monsters`. None if nothing there can do yet what this procedure does, or what
    /// comes of it.
    pub fn ours_turns(&self, kind: MonsterNumber, seed: u64) -> Option<(Seen, bool)> {
        let mut ours = Ours::new(self, seed);
        let who = ours.ids[0];
        // Whoever is gone by then had a turn.
        let is_all = match procedures::turn(&mut ours, who, kind)? {
            Ok(Procedure::Everything(_)) | Err(Gone) => true,
            Ok(Procedure::GoesOn(_)) => false,
            Ok(Procedure::Missing) => unreachable!("it has one"),
        };
        ours.can_all.then(|| (ours.seen(), is_all))
    }

    /// How much a blow of the first one does that lands, with `game::fight`. The driver says the same
    /// for `lands 0`.
    pub fn ours_lands(&self, seed: u64) -> i32 {
        let mut ours = Ours::new(self, seed);
        let me = ours.ids[0];
        let held = ours.world.worn(me, Slot::Wielded);
        let kind = held
            .and_then(|held| ours.world.item(held))
            .map(|it| it.kind);
        let weapon = held.filter(|_| kind == Some(ItemKind::Weapon.into()));
        let power = Power::of(&ours.world, me, weapon).unwrap();
        power.draw(&mut ours.random)
    }

    /// Whether the second one is safe from what the first one does to them by this, with
    /// `World::is_safe`, and how many numbers were drawn for it. The driver says the same for `saves`.
    pub fn ours_saves(&self, by: Skill, bonus: i32, against: Immunities, seed: u64) -> (bool, u32) {
        let mut ours = Ours::new(self, seed);
        let (who, whom) = (ours.ids[0], ours.ids[1]);
        let is_safe = ours
            .world
            .is_safe(whom, who, by, bonus, against, &mut ours.random);
        (is_safe, ours.random.drawn)
    }

    /// The same with `game::spells`.
    pub fn ours(&self, spell: &Cast) -> Seen {
        let mut ours = Ours::new(self, spell.seed);
        let working = Working {
            spell: spell.spell,
            level: spell.level,
            source: spell.source,
            caster: ours.ids[0],
            on: spell.on.as_ref().map(|on| match on {
                On::Person(who) => Goal::Somebody(ours.ids[*who]),
                On::Thing(what) => Goal::Something(ours.things[*what]),
                On::Words(words) => Goal::Words(words.as_bytes()),
            }),
        };
        let fate = work(&mut ours, working).unwrap_or_else(|missing| panic!("{missing:?}"));
        let is_there = match working.on {
            Some(Goal::Somebody(who)) => ours.world.character(who).is_some(),
            Some(Goal::Something(_) | Goal::Words(_)) | None => true,
        };
        assert_eq!(fate == Fate::Lives, is_there);
        ours.seen()
    }
}

/// What it is for: a number in [`Scene::people`] or [`Scene::things`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum On {
    Person(usize),
    Thing(usize),
    /// What somebody typed behind the name of the spell.
    Words(String),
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
            newcomers: 0,
            charges: Vec::new(),
            known: Vec::new(),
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
                "log" => (seen.events).push(Event::Logged(text(words[0]).trim_end().to_owned())),
                "hurt" => seen.events.push(Event::Hurt {
                    by: number(0),
                    who: number(1),
                    points: number(2),
                    with: number(3),
                }),
                "hits" => seen.events.push(Event::Struck {
                    by: number(0),
                    who: number(1),
                    with: number(2),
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
                "saves" => seen.events.push(Event::Saved { who: number(0) }),
                "thing" => seen.things.push(ThingAfter {
                    at: [number(0), number(1)],
                    behind: number(2),
                    number: number(3),
                    kind: number(4),
                    flags: ItemFlags(words[5].parse().unwrap()),
                    values: (6..10).map(number).collect(),
                    beat: number(10),
                    effects: (11..words.len())
                        .step_by(2)
                        .map(|on| [number(on), number(on + 1)])
                        .collect(),
                }),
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
                    experience: number(10),
                    alignment: number(11),
                    conditions: [12, 13, 14].map(number),
                    roams: number(15) != 0,
                    gold: number(16),
                    effects: numbers(&words[17..].join(" "))
                        .chunks(11)
                        .map(|effect| effect.try_into().unwrap())
                        .collect(),
                }),
                "charge" => seen.charges.push((number(0), number(1))),
                "knows" => seen.known.push([number(0), number(1), number(2)]),
                "newcomers" => seen.newcomers = number(0),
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
    corpses: Vec<ItemId>,
    /// What each has read since the last event.
    read: Vec<String>,
    flees: Vec<bool>,
    shields: Vec<Shield>,
    random: Seeded,
    events: Vec<Event>,
    charges: Vec<(i64, i64)>,
    /// Nothing has been missing so far of what a monster has chosen.
    can_all: bool,
}

/// Somebody has to be in a monster that types something: a god of this trust, whose own body is nowhere.
const BEHIND_A_MONSTER: i8 = 9;

impl<'a> Ours<'a> {
    fn new(scene: &'a Scene, seed: u64) -> Ours<'a> {
        let mut world = World::new(scene.kinds.known().clone());
        // The driver leaves PKILLABLE at 0.
        world.allow_duels(Duels::Off);
        let room = |world: &World, place: Place| world.find_room(place.room()).unwrap();
        let here = room(&world, Place::Here);
        let here = world.room_mut(here).unwrap();
        here.sector = scene.sector.into();
        here.flags = scene.flags;
        let pattern = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let (pattern, _) = world.extract_character(pattern, Things::Go).unwrap();
        let pattern = pattern.with(Money::default());
        let mut ids: Vec<CharacterId> = Vec::new();
        for person in &scene.people {
            let (flags, bonds) = Unbound::split(Flags {
                affected: person.affected,
                more: person.more,
                immunity: person.immunity,
            });
            let mut newcomer = pattern.clone();
            let name = format!("person{}", ids.len());
            newcomer.about.short_description = name.as_str().into();
            newcomer.causes = Causes::new(person.numbers(), OwnFlags::OfRace, Effects::default());
            let position = person.position.into();
            // Nobody comes dying: they are wounded here.
            let whole = person.hit_points.max(1);
            newcomer.life = Life::new(whole, position, person.experience, person.classes.levels);
            newcomer.conditions = person.conditions;
            newcomer.energy = Energy::new(person.mana, person.moves);
            newcomer.traits.race = person.race;
            newcomer.traits.alignment = person.alignment;
            let player = |world: &mut World, newcomer| {
                let mut player = Player::default();
                player.learned.classes = person.classes.set.0;
                player.rank.trust = person.is_god.into();
                let mut skills = Vec::new();
                for (spell, percent) in &person.knows {
                    let place = usize::from(spell.number());
                    skills.resize(skills.len().max(place + 1), Learned::default());
                    skills[place].learned = *percent;
                }
                player.learned.skills = skills.into_iter().collect();
                world.enter_player(login(&name), newcomer, player)
            };
            let id = match person.body {
                Body::Monster => {
                    newcomer.traits.flags = match person.is_god {
                        true => MonsterFlags::ISNPC.with(MonsterFlags::IMMORTAL),
                        false => MonsterFlags::ISNPC,
                    };
                    let monster = Monster::new(MONSTER, name.as_str().into());
                    world.enter_monster(monster, newcomer).unwrap()
                }
                Body::Player => player(&mut world, newcomer),
                Body::ShapeOf(kind) => {
                    let about = newcomer.about.clone();
                    let own = player(&mut world, newcomer);
                    let id = world.new_monster(kind, NOW, &mut Lowest).unwrap();
                    *world.about_mut(id).unwrap() = about;
                    in_shape(&mut world, own, id);
                    assert!(world.name_monster(id, "beast".into()));
                    let _ = world.take_position(id, person.position);
                    id
                }
                Body::OfKind(kind) => {
                    let id = world.new_monster(kind, NOW, &mut Lowest).unwrap();
                    *world.about_mut(id).unwrap() = newcomer.about;
                    assert!(world.name_monster(id, name.as_str().into()));
                    let made = *world.character(id).unwrap().energy();
                    world.pay_mana(id, i32::from(made.mana()) - i32::from(person.mana));
                    world.pay_movement(id, i32::from(made.movement()) - i32::from(person.moves));
                    let _ = world.take_position(id, person.position);
                    id
                }
            };
            assert!(world.choose(id, PlayerFlags::COLOR, person.sees_colors));
            if person.is_monster() {
                for class in Class::ALL {
                    if person.classes.set.has(class) {
                        world.takes_up(id, class, |_| None);
                    }
                }
                for (spell, percent) in &person.knows {
                    world.teach(id, *spell, Known(*percent));
                }
            }
            assert!(world.choose(id, PlayerFlags::PKILLER, person.kills));
            // What its kind has is not in the driver.
            let (hand, outside) = (Purse::Hand(id), Purse::Outside(Outside::New));
            let has = world.gold_in(hand).unwrap() as u32;
            world.pay(hand, outside, has).unwrap();
            world.pay(outside, hand, person.gold).unwrap();
            // As in the server, nothing gives them these: the first effect that gives the same takes
            // it with it when it ends.
            world.effects_mut(id).unwrap().set(flags);
            let room = room(&world, person.place);
            let _ = world.enter(id, room).unwrap();
            // One that its kind describes has come with other numbers than these.
            let is = world.character(id).unwrap();
            let (has, was) = (is.life().hit_points(), is.traits().alignment);
            world.heal(id, person.hit_points - has, person.hit_points);
            let wound = world.hurt(id, (has - person.hit_points).max(0));
            assert!(wound.is_none(), "nobody is dead at the start");
            world.leans(id, person.alignment - was);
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
            for grown in &person.grown {
                let effect = Effect {
                    of: grown.skill.number().try_into().unwrap(),
                    left: 0,
                    change: grown.change,
                    lasts: Lasts::Mana {
                        cost: grown.mana.into(),
                        form: grown.hands.map_or(Form::Body, Form::Hands),
                    },
                    bonus: 0,
                    caster: Some(id),
                };
                world.effects_mut(id).unwrap().begin(effect);
            }
            if let Some(leader) = person.follows {
                world.follow(id, ids[leader]).unwrap();
            }
            bind(&mut world, id, bonds);
            ids.push(id);
        }
        for (place, (who, person)) in ids.iter().zip(&scene.people).enumerate() {
            if person.is_monster() && !person.is_away {
                let mut god = Player::default();
                god.rank.trust = BEHIND_A_MONSTER;
                let name = format!("behind{place}");
                let god = world.enter_player(login(&name), pattern.clone(), god);
                world.borrow(god, *who).unwrap();
            }
            if let Some(mount) = person.rides {
                world.ride(*who, ids[mount]).unwrap();
            }
            if let Some(whom) = person.fights {
                let _ = world.start_fight(*who, ids[whom]);
            }
            if let Some(position) = person.falls {
                let _ = world.take_position(*who, position);
            }
        }
        let mut things = Vec::new();
        for thing in &scene.things {
            let place = match thing.at {
                At::Worn(who, slot) => ItemPlace::Worn(ids[who], slot),
                At::Carried(who) => ItemPlace::Carried(ids[who]),
                At::OnTheFloor(place) => ItemPlace::Room(room(&world, place)),
                At::Inside(what) => ItemPlace::Inside(things[what]),
            };
            // Also where the game knows no kinds, it has things.
            let kind = Kinds::All.known().items.find(thing.number);
            let mut item = match kind {
                Some(kind) => making::exact_item(kind, &mut Lowest),
                None => blank(ItemNumber::NONE),
            };
            if kind.is_none() {
                item.name = "something".into();
                item.short_description = "something".into();
            }
            item.flags = thing.flags;
            item.values = thing.values;
            item.effects = thing.effects;
            things.push(world.add_item(item, place).unwrap());
        }
        Ours {
            scene,
            world,
            ids,
            things,
            corpses: Vec::new(),
            read: vec![String::new(); scene.people.len()],
            flees: scene.people.iter().map(|person| person.flees).collect(),
            shields: scene.people.iter().map(|person| person.shield).collect(),
            random: Seeded::new(seed),
            events: Vec::new(),
            charges: Vec::new(),
            can_all: true,
        }
    }

    fn place(&self, who: CharacterId) -> usize {
        let who = self.world.body_of(who);
        self.ids.iter().position(|id| *id == who).unwrap()
    }

    fn number(&self, who: CharacterId) -> i64 {
        self.place(who).try_into().unwrap()
    }

    fn person(&self, who: CharacterId) -> &Person {
        &self.scene.people[self.place(who)]
    }

    fn bury(&mut self, death: Death) {
        let corpse = blank(ItemNumber::NONE);
        let buried = self.world.bury(death.unrewarded(), corpse, &mut Lowest);
        // The server makes no corpse here, and so no pile of their gold.
        if let Some(corpse) = buried.expect("they die once").corpse {
            let mut new = self.world.with_all_inside(corpse);
            new.retain(|item| !self.things.contains(item));
            self.corpses.extend(new);
        }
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

    /// They lose so many hit points, and may die of it.
    fn wounds(&mut self, who: CharacterId, points: i32) -> Fate {
        let Some(death) = self.world.hurt(who, points) else {
            return Fate::Lives;
        };
        self.bury(death);
        Fate::Died
    }

    fn seen(mut self) -> Seen {
        self.happens(None);
        let mut waits = Waits::default();
        waits.take(&mut self.world);
        let after = |id: &CharacterId| {
            let Some(character) = self.world.character(*id) else {
                return DEAD;
            };
            // A monster waits by itself, also if a player stands in for it.
            let person = self.person(*id);
            let is_connected = person.is_monster() || !person.is_away;
            let room = self
                .world
                .room_of(*id)
                .and_then(|room| self.world.room(room));
            let effects = character
                .causes()
                .effects()
                .list()
                .iter()
                .filter(|(_, effect)| effect.of != NO_SKILL)
                .map(|(_, effect)| {
                    let (mana, form) = match effect.lasts {
                        Lasts::Mana { cost, form } => (cost, form),
                        _ => (0, Form::Unchanged),
                    };
                    let hands = match form {
                        Form::Hands(hands) => strike(hands),
                        Form::Unchanged | Form::Body => 0,
                    };
                    let Change { on, by, flags } = effect.change;
                    [
                        effect.of.into(),
                        effect.left.into(),
                        by,
                        on.into(),
                        flags,
                        mana.into(),
                        effect.caster.map_or(-1, |caster| self.number(caster)),
                        effect.bonus.into(),
                        matches!(effect.lasts, Lasts::Rounds).into(),
                        effect.lasts.is_a_form().into(),
                        hands,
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
                waits: waits.of(&self.world, *id, is_connected),
                moves: character.energy().movement().into(),
                hit_points: character.life().hit_points().into(),
                experience: character.life().experience(),
                alignment: character.traits().alignment.into(),
                conditions: [Condition::Drunk, Condition::Full, Condition::Quenched]
                    .map(|which| character.conditions().of(which).into()),
                roams: character.kind() != Kind::Player
                    && character.traits().flags.has(MonsterFlags::ROAM),
                gold: self.world.gold_in(Purse::Hand(*id)).unwrap(),
                effects: effects.collect(),
            }
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        let whose = |who: &CharacterId| self.ids.iter().position(|id| id == who).unwrap() as i64;
        let thing = |(id, item): (ItemId, &Item)| ThingAfter {
            at: match self.world.place(id) {
                Some(ItemPlace::Carried(who)) => [-1, whose(&who)],
                Some(ItemPlace::Worn(who, slot)) => [slot.number() as i64, whose(&who)],
                Some(ItemPlace::Room(room)) => [-2, self.world.room(room).unwrap().number().0],
                Some(ItemPlace::Inside(other)) => {
                    let place = self.things.iter().position(|id| *id == other);
                    place.map_or(LOST, |place| [-3, place as i64])
                }
                None => LOST,
            },
            behind: match self.world.place(id) {
                Some(place @ ItemPlace::Carried(_)) => {
                    let place = self.world.items_in(place).position(|other| other == id);
                    place.unwrap() as i64
                }
                _ => 0,
            },
            number: item.number().0.into(),
            kind: item.kind.number().into(),
            flags: item.flags,
            // With the coins of a pile.
            values: self
                .world
                .values_as_saved(id)
                .unwrap()
                .map(i64::from)
                .to_vec(),
            beat: item.beat.into(),
            effects: (item.effects.iter())
                .map(|effect| [effect.on.into(), effect.by])
                .collect(),
        };
        let known = self.ids.iter().filter_map(|id| {
            self.world.character(*id)?.player()?;
            // With what they wear and are under for it.
            let known = |skill: &Skill| Some((*skill, self.world.skill_of(*id, *skill)?));
            let known = Skill::ALL.iter().filter_map(known);
            let known = known.filter(|(_, percent)| *percent > 0);
            Some(known.map(|(skill, percent)| [whose(id), skill.number().into(), percent.into()]))
        });
        let known = known.flatten().collect();
        let items: Vec<_> = self.world.items().collect();
        let items = items.into_iter().rev();
        Seen {
            things: (items.filter(|(id, _)| !self.corpses.contains(id)))
                .map(thing)
                .collect(),
            people: self.ids.iter().map(after).collect(),
            newcomers: (self.world.characters())
                .filter(|(id, _)| !self.ids.contains(&self.world.body_of(*id)))
                // A god who was in a monster that is dead is nowhere, as before.
                .filter(|(id, _)| self.world.room_of(*id).is_some())
                .count() as i64,
            events: self.events,
            charges: self.charges,
            known,
            drawn: self.random.drawn,
        }
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, room: RoomId) -> bool {
        self.scene.is_dark && Some(room) == self.world.find_room(Place::Here.room())
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        match self.person(who).is_away {
            true => Attention::Away,
            false => Attention::Reads,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let all = self.ids.iter().rev().copied();
        all.filter(|who| !self.person(*who).is_away).collect()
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
        let text = String::from_utf8(text.to_vec()).unwrap();
        self.happens(Some(Event::Logged(text)));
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

impl Breaks for Ours<'_> {
    fn breaks(&mut self, _: CharacterId, _: ItemId) {
        unreachable!("only what has no sides breaks: that is for conformance::blow");
    }
}

impl Strikes for Ours<'_> {
    fn strikes(&mut self, by: CharacterId, who: CharacterId, blow: Blow) -> Result<Here, Gone> {
        let with = match blow {
            Blow::Plain => -1,
            Blow::Backstab => Skill::Backstab.number().into(),
            Blow::OffHand | Blow::Missile => unreachable!("no skill does {blow:?}"),
        };
        self.happens(Some(Event::Struck {
            by: self.number(by),
            who: self.number(who),
            with,
        }));
        self.world.still_there(by)
    }
}

impl learning::Scene for Ours<'_> {
    fn saves(&mut self, who: CharacterId) {
        self.happens(Some(Event::Saved {
            who: self.number(who),
        }));
    }
}

impl Peace for Ours<'_> {
    fn has_peace(&self) -> bool {
        true
    }
}

impl Listening for Ours<'_> {
    fn has_quests(&self) -> bool {
        false
    }

    fn set_quests(&mut self, _: bool) {
        unreachable!("no god is asked");
    }
}

impl recovery::Scene for Ours<'_> {
    fn now(&self) -> UnixTime {
        NOW
    }

    fn idles(&mut self, _: CharacterId) {
        unreachable!("no hour passes");
    }
}

impl abilities::Scene for Ours<'_> {
    fn most(&self, who: CharacterId) -> game::fight::Most {
        recovery::most(self, who)
    }

    fn sets_off(&mut self, who: CharacterId, what: Skill, on: CharacterId) {
        assert_eq!(who, self.player());
        self.can_all &= goes_off(self, what, on).is_ok();
    }
}

impl Magic for Ours<'_> {
    fn is_raining(&self) -> bool {
        self.scene.sky >= 2
    }

    fn is_night(&self) -> bool {
        self.scene.sun == 0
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

    fn now(&self) -> UnixTime {
        NOW
    }

    fn hurt(&mut self, by: CharacterId, who: CharacterId, points: i32, with: Means) -> Fate {
        // As in the server, nobody hurts who is gone, or hurts after that.
        if [by, who]
            .iter()
            .any(|one| self.world.character(*one).is_none())
        {
            return Fate::Lives;
        }
        self.happens(Some(Event::Hurt {
            by: self.number(by),
            who: self.number(who),
            points: points.into(),
            with: with.number().into(),
        }));
        // As in the server, nobody hurts themselves.
        if by == who {
            return Fate::Lives;
        }
        if let Some(death) = self.world.hurt(who, points) {
            if self.person(who).avenged {
                let killer = self.world.kill(by).expect("they are there");
                self.bury(killer);
            }
            self.bury(death);
            return Fate::Died;
        }
        let place = self.place(who);
        match std::mem::replace(&mut self.shields[place], Shield::None) {
            Shield::None => {}
            Shield::Rocks => self.world.holds_back(by, 24),
            Shield::Kills => {
                let whole = self.world.character(by).unwrap().life().hit_points();
                assert_eq!(self.wounds(by, whole + 11), Fate::Died);
            }
        }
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
            // The server puts each before those that it has.
            self.charges.insert(0, (of, self.number(on)));
        }
    }

    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Skill) {
        self.happens(Some(Event::Noticed {
            who: self.number(monster),
            caster: self.number(caster),
            spell: spell.number().into(),
        }));
    }

    fn lacks(&mut self, _: CharacterId, spell: Skill) {
        panic!("{spell:?} is not here yet");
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
