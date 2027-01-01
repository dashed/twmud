//! A spell goes off, or somebody uses a skill, in the C++ server (`drive/spells.c`) and with
//! `game::spells::working` and `game::skills::feats`: who is around, and all that comes of it, from
//! both ends.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::iter;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use game::calendar::weather::Sky;
use game::calendar::{Clock, SECONDS_IN_A_YEAR, UnixTime};
use game::carrying::Handling;
use game::channels::Listening;
use game::channels::log::LogLine;
use game::class::{Class, Classes, Levels};
use game::commands::{Actor, Call, CommandNumber, Handler, Whose};
use game::decay::{self, How};
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Form, Hands, Lasts};
use game::effects::numbers::{Numbers, Strength};
use game::fight::{Blow, Breaks, Flees, Means, Missile, Power, Strikes};
use game::following::Obeying;
use game::monsters::Procedure;
use game::monsters::abilities::{self, NotHere, goes_off};
use game::monsters::guard;
use game::monsters::procedures;
use game::movement::Arrives;
use game::newcomers::{Making, Parts};
use game::player::ToWrite;
use game::player::saving::Saving;
use game::program::Handled;
use game::pulse::{Event as Due, Heart};
use game::random::{Chances, Random};
use game::recovery;
use game::riding;
use game::save::record::{self, Skill as Learned};
use game::save::{InFile, Installed, Writable};
use game::scraps::{self, Harm};
use game::session::{Name, Pager, Reader};
use game::shapes;
use game::sight::View;
use game::skills::feats::use_skill;
use game::skills::mind::suggest;
use game::skills::{Aura, Known, Played, Skill, auras};
use game::slot::Slot;
use game::spells::working::{Fate, Goal, Magic, Source, Working, work};
use game::spells::{due, together, use_magic};
use game::telling::{Attention, Connections, Line, Noticed, Pages, Stage, Telling};
use game::wearing;
use game::world::code::{Coded, ItemKind, Sector, Sex};
use game::world::flags::{
    AffectFlags, DoorFlags, Immunities, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags,
    RoomFlags,
};
use game::world::live::Beat;
use game::world::live::money::{Outside, Purse};
use game::world::live::player::Home;
use game::world::live::trail::{Quarry, Range, Ways};
use game::world::live::{
    Causes, Character, CharacterId, Condition, Conditions, Death, Duels, Energy, Gone, Here, Item,
    ItemId, Life, Money, Monster, OwnFlags, Remains,
};
use game::world::live::{
    Kind, Place as ItemPlace, Player, RoomId, Settled, Things, Timer, Unbound, World,
};
use game::world::making;
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{
    Action, Command as ZoneCommand, Definitions, Effect as Property, Exit, Immunity, MOST_EFFECTS,
};
use game::world::text::Text;
use game::zones::Sweeps;
use rules::position::Position;

use crate::arrivals::login;
use crate::drive::{Program, numbers};
use crate::effects::counted;
use crate::effects::rust::timer_of;
use crate::following;
use crate::land::strike;
use crate::mail::whose;
use crate::places::{Lowest, MONSTER, NO_SKILL, bind, blank, seat};
use crate::playable::plain_character;
use crate::repo;
use crate::shapes::in_shape;
use crate::shops::Goods;
use crate::typed::{self, types};
use crate::waits::Waits;
use crate::world::{NOW, Seeded, parts, with_rooms};

/// Where somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Where the spell goes off.
    Here,
    /// In another room of the same zone.
    Near,
    /// In one more of that zone.
    Beyond,
    Far,
}

impl Place {
    pub fn room(self) -> RoomNumber {
        RoomNumber(match self {
            Place::Here => 1,
            Place::Near => 2,
            Place::Beyond => 3,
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

/// A named player can use the same in-memory disk as in the other save comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerFile {
    pub name: &'static str,
    pub full: bool,
}

/// Somebody who is around. The first of them lets out the spell.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// A player with a save needs a name of letters only. Others are person0, person1, and so on.
    pub file: Option<PlayerFile>,
    pub place: Place,
    pub body: Body,
    /// Nobody is connected to them: a player who has lost their link, or a monster like any other.
    pub is_away: bool,
    /// Whoever plays is writing a text, and reads only what is for them alone.
    pub writes: bool,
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
    /// What the last death of a player took from them.
    pub last_death: Option<Took>,
    pub sex: Sex,
    /// They read colors.
    pub sees_colors: bool,
    /// They are known to kill players.
    pub kills: bool,
    /// To another room, as soon as they are hurt.
    pub flees: bool,
    /// What befalls whoever hurts or strikes them first.
    pub shield: Shield,
    pub hands: BareHands,
    /// Whoever kills them dies first, of their last wish.
    pub avenged: bool,
    /// A blow is the end of them.
    pub frail: bool,
    /// In hand.
    pub gold: u32,
    /// Flags of their own. What charms a player is no such flag, but an effect: see [`Person::under`].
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
    /// They hold whom they fight.
    pub holds: bool,
    /// So many blows more they have in their next turn.
    pub blows: i16,
    /// Whom in another room they hunt already.
    pub hunts: Option<usize>,
    /// Whom they have learned to hate.
    pub hates: Option<usize>,
    /// They have made ready for an ambush.
    pub is_ready: bool,
    /// How they sit or rest since then.
    pub falls: Option<Position>,
    /// Effects that they are under already, the oldest first.
    pub under: Vec<(Skill, u8, Change)>,
    /// And then what they have made of their own body, for as long as they have the mana.
    pub grown: Vec<Grown>,
    /// The room to which a player goes home. 0 for none.
    pub home: i32,
    /// What a player has set.
    pub chosen: PlayerFlags,
    /// What a monster is like.
    pub nature: MonsterFlags,
    /// One of the greatest gods.
    pub is_lord: bool,
}

/// What a death has taken from a player: a level of this class, and experience. They had so much.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Took {
    pub class: Class,
    pub level: u8,
    pub experience: u32,
}

impl Took {
    fn numbers(this: Option<Took>) -> [i64; 3] {
        this.map_or([-1, 0, 0], |took| {
            [took.class as i64, took.level.into(), took.experience.into()]
        })
    }

    fn death(self) -> record::Death {
        record::Death {
            class: self.class as i8,
            level: self.level,
            experience: self.experience,
        }
    }
}

/// Whose corpse something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dead {
    Monster(MonsterNumber),
    /// One of [`Scene::people`] whom somebody plays.
    Player(usize),
    /// A player who is not in the game, or never was.
    Away(Option<Away>),
}

/// The save of somebody who is not in the game. The level is that of a mage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Away {
    pub level: u8,
    pub constitution: u8,
    pub experience: u32,
    pub last_death: Option<Took>,
    /// No other save can take its place.
    pub is_refused: bool,
}

impl Away {
    fn save(&self, name: &Name) -> Writable {
        let name = std::str::from_utf8(name.as_bytes()).unwrap();
        let mut save = plain_character(name);
        save.level = [0; 16];
        save.level[Class::Mage as usize] = self.level;
        save.max_level = save.level;
        save.abilities[5] = self.constitution;
        save.points.exp = self.experience.try_into().unwrap();
        save.reserve = self.last_death.map(|took| {
            let experience = took.experience.try_into().unwrap();
            (took.class as u8, took.level, experience)
        });
        (save.objects, save.affects) = (Vec::new(), Vec::new());
        game::save::read(&save.encode()).unwrap().exact().unwrap()
    }
}

/// An effect of which the hour or the round is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passes {
    /// One of [`Scene::people`].
    pub who: usize,
    /// The newest of this skill.
    pub of: Skill,
    /// From whom they have it. None if whoever that was is gone, and for what they have made of themselves.
    pub by: Option<usize>,
    /// What makes it easier to get rid of it.
    pub bonus: i32,
    pub is_a_stun: bool,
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
    /// One of the kinds in the file, the surviving number from a save,
    /// or [`ItemNumber::NONE`] for something that never had one.
    pub number: ItemNumber,
    pub flags: ItemFlags,
    pub values: [i32; 4],
    pub effects: [Property; MOST_EFFECTS],
    /// So many hours are left. It is gone after them in this way, or stays.
    pub hours: i32,
    pub rots: Option<How>,
    /// It is somebody's corpse.
    pub died: Option<Dead>,
    pub left: Option<Left>,
    pub program: Option<Does>,
}

/// What somebody has left who is dead, as the game calls it: `corpse goblin`, and the corpse of goblin. Without
/// [`Thing::died`] they were a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// A corpse, a carcass or remains.
    pub what: &'static str,
    /// A single word.
    pub name: &'static str,
    pub level: u8,
    pub weight: i32,
}

/// What a program of a thing does when somebody puts it on, takes it off or picks it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// The thing is gone.
    Vanish,
    /// All that they carry lies on the floor.
    DropAll,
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
            program: None,
            hours: 0,
            rots: None,
            died: None,
            left: None,
        };
        let is_there = Kinds::All.known().items.find(number).is_some();
        assert!(is_there || number == ItemNumber::NONE, "no {number:?}");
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

    /// Something with a number left in a save but no entry in the world.
    pub fn from_an_old_save(at: At) -> Thing {
        let missing = ItemNumber(32767);
        assert!(Kinds::All.known().items.find(missing).is_none());
        Thing {
            number: missing,
            ..Thing::new(at, ItemNumber::NONE)
        }
    }

    /// The driver only puts what is worn in its place, but in the game its wearer has all that it gives.
    /// So it gives nothing here but what is not for the wearer: what helps the thing itself
    /// (`APPLY_SAVING_SPELL` and `APPLY_SAVE_ALL`), and the pages of a book (`APPLY_BOOK_SPELL`).
    fn check(&self) {
        let is_for_itself = |effect: &Property| [0, 24, 25, 51].contains(&effect.on);
        let is_worn = matches!(self.at, At::Worn(..));
        assert!(
            !is_worn || self.effects.iter().all(is_for_itself),
            "worn things are made by Thing::new for their place: {self:?}"
        );
    }
}

/// What happens in a scene after all that was before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Somebody casts a level one spell on another person.
    Cast { by: usize, spell: Skill, on: usize },
    /// The first one types this.
    Types(String),
    /// Somebody else types this.
    AlsoTypes(usize, String),
    /// A monster without items dies.
    Dies(usize),
    /// So many pulses pass for what goes on by itself.
    Pulses(u32),
    /// One pulse in the next second of the clock.
    Second,
    /// Somebody is in another room from now on.
    GoesTo(usize, Place),
    /// The empty field is replaced by one with the same number.
    Rebuild,
    /// The original field is now in another zone.
    Rezone,
}

/// Whether the first one is gone by now.
fn is_over(seen: &[Seen]) -> bool {
    seen.last()
        .is_some_and(|seen| seen.people[0].room.is_none())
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
    /// The small set, without the bottle in which a druid brews a potion.
    NoBottle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub sector: Sector,
    /// Of the room where the spell goes off.
    pub flags: RoomFlags,
    /// The other rooms of which something is to be said. What else there is is inside, with no flag.
    pub rooms: Vec<Elsewhere>,
    /// There is no such room.
    pub without: Option<RoomNumber>,
    pub doors: Vec<Door>,
    /// `SKY_*` in structs.h: from 2 on it rains.
    pub sky: u8,
    /// `SUN_*` in structs.h: at 0 it is night.
    pub sun: u8,
    /// Nobody sees anything here, whatever the sun does.
    pub is_dark: bool,
    /// It is a month in which no rain falls, but snow.
    pub snows: bool,
    pub people: Vec<Person>,
    pub things: Vec<Thing>,
    pub kinds: Kinds,
}

/// Neither hungry nor thirsty nor drunk.
pub const SATED: Conditions = Conditions::new(0, 20, 20);

/// A player without anything special.
pub fn somebody() -> Person {
    Person {
        file: None,
        place: Place::Here,
        body: Body::Player,
        is_away: false,
        writes: false,
        is_god: false,
        classes: Classes::default(),
        constitution: 10,
        abilities: [10; 5],
        race: 0,
        alignment: 0,
        knows: Vec::new(),
        immunity: against(Immunities::POISON, 0),
        saving_throws: [0; 5],
        hit_points: 100_000,
        most: Most {
            hit_points: 100_000,
            mana: 100,
            moves: 100,
        },
        experience: 0,
        last_death: None,
        sex: Sex::Neutral,
        sees_colors: false,
        kills: false,
        flees: false,
        shield: Shield::None,
        hands: BARE,
        avenged: false,
        frail: false,
        gold: 0,
        affected: AffectFlags::default(),
        more: MoreAffectFlags::default(),
        mana: 100,
        moves: 100,
        conditions: SATED,
        position: Position::Standing,
        follows: None,
        rides: None,
        fights: None,
        holds: false,
        blows: 0,
        hunts: None,
        hates: None,
        is_ready: false,
        falls: None,
        under: Vec::new(),
        grown: Vec::new(),
        home: 0,
        chosen: PlayerFlags::default(),
        nature: MonsterFlags::default(),
        is_lord: false,
    }
}

pub fn in_a_field(people: Vec<Person>) -> Scene {
    Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: 2,
        is_dark: false,
        snows: false,
        people,
        things: Vec::new(),
        kinds: Kinds::Some,
    }
}

/// A room to which a spell can lead. It can be the one where it goes off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elsewhere {
    pub number: RoomNumber,
    pub sector: Sector,
    pub flags: RoomFlags,
    /// For more than so many there is no place, if the flags say that this counts.
    pub most: u8,
}

/// An exit of a room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    pub from: Place,
    pub way: Direction,
    /// There may be no such room.
    pub to: RoomNumber,
    /// Words that mean it, or none.
    pub names: &'static str,
    pub flags: DoorFlags,
    pub key: ItemNumber,
}

/// The gates of the astral plane.
pub const GATES: [RoomNumber; 4] = [
    RoomNumber(7601),
    RoomNumber(7618),
    RoomNumber(7633),
    RoomNumber(7650),
];

/// Where the wraith waits that hunts for the rings of the hero.
pub const HOME_OF_THE_WRAITH: RoomNumber = RoomNumber(3214);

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
    /// The first call to fight.c by an aura, before the words and the blow.
    Aura {
        by: i64,
        who: i64,
        points: i64,
        with: i64,
    },
    /// Somebody else has them do what this line says.
    Obeys {
        who: i64,
        line: String,
    },
    Hurt {
        by: i64,
        who: i64,
        points: i64,
        with: i64,
        /// The attacker’s mana at impact, before any further charge.
        mana: i64,
    },
    /// All read of a blow, and nobody is hurt by it.
    Shown {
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
    /// This thing comes to where they are, out of the air: which way it goes, and through so many exits.
    Reaches {
        by: i64,
        who: i64,
        thing: i64,
        way: i64,
        rooms: i64,
        /// How many pulses they still have to wait at the time of impact.
        waits: i64,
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
    /// The file of somebody who is not in the game is written. The class is the one that their last death
    /// has cost a level, if that can still be undone.
    Kept {
        level: i64,
        experience: i64,
        class: i64,
    },
    /// The programs of a thing run after somebody handles it.
    Handled {
        thing: i64,
        who: i64,
        how: Handled,
    },
    /// As if standing in this room.
    Scries {
        who: i64,
        room: i64,
    },
    /// They are to take a step without followers.
    Pushed {
        who: i64,
        way: i64,
    },
    /// The direction chosen by go_direction for do_move.
    Walks {
        who: i64,
        way: i64,
    },
    /// Around themselves.
    Looks {
        who: i64,
    },
    /// They are in a room where everybody dies.
    Trapped {
        who: i64,
    },
    /// They run away.
    Flees {
        who: i64,
    },
    /// Somebody who was not in the game before says this.
    Says(String),
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub events: Vec<Event>,
    pub people: Vec<After>,
    /// All in the game, the oldest first.
    pub things: Vec<ThingAfter>,
    /// The monsters that were not there before. In [`Seen::people`] they come behind the others.
    pub built: Vec<Built>,
    /// Each exit of the three rooms: where it is, on which way, and its flags.
    pub doors: Vec<[i64; 3]>,
    pub sky: i64,
    /// Each caster's unclaimed energy, newest first. Caster, spell and original target.
    pub charges: Vec<(i64, i64, i64)>,
    /// Whether the first one gathers charges, and how long since they paid.
    pub absorbing: Option<(bool, i64)>,
    /// The spell of each kick and whether it is twice as strong, oldest first.
    pub held: Vec<(i64, bool)>,
    /// Active rites of the caster, including each pulse of energy separately.
    pub rites: Vec<i64>,
    /// Who is still ready for an ambush.
    pub ready: Vec<usize>,
    /// Everyone waiting to probe, and the monster each of them chose.
    pub probes: Vec<(i64, i64)>,
    /// The players still here, their level in each class, what their last death took,
    /// and whether they are marked as thieves.
    pub players: Vec<Vec<i64>>,
    /// What they know: who, which skill, and how well in percent.
    pub known: Vec<[i64; 3]>,
    pub drawn: u32,
    /// Who fights whom, new monsters aside.
    pub fights: Vec<(i64, i64)>,
    /// Who holds whom.
    pub holds: Vec<(i64, i64)>,
    /// Who has more blows in their next turn, or fewer, and how many.
    pub blows: Vec<(i64, i64)>,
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
    /// Whom they ride, or -1.
    pub mount: i64,
    /// The same for whom they follow.
    pub leader: i64,
    /// Of what a monster is like, what a spell can change: [`TAMED`].
    pub nature: MonsterFlags,
    /// A monster that goes anywhere, as one does that has been sent to hunt somebody.
    pub roams: bool,
    pub gold: i64,
    pub constitution: i64,
    /// For each effect, the newest first: spell, hours, by how much, on what, flags, mana,
    /// caster, how much it helps a saving throw against it, whether it goes by rounds, whether more
    /// has to be done at its end, and how bare hands strike by it.
    pub effects: Vec<[i64; 11]>,
}

/// What a monster is like that a spell has called: what [`After`] does not say.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub kind: i64,
    pub level: i64,
    pub most_hit_points: i64,
    pub race: i64,
    pub sex: i64,
    pub to_hit: i64,
    pub to_damage: i64,
    pub dice: i64,
    pub sides: i64,
    pub blows: i64,
    pub armor: i64,
    /// As [`counted`] has them.
    pub abilities: Vec<i64>,
    /// How much more than others of its level.
    pub most_mana: i64,
    pub most_moves: i64,
    /// How old it is.
    pub years: i64,
    /// A warrior level alone does not give a warrior class.
    pub classes: i64,
    pub names: String,
    /// What stands in the room where it is.
    pub looks: String,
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
    /// After so many it is gone, if it perishes.
    pub hours: i64,
    /// How it is gone after them, as [`How`] counts them, or -1 if it stays.
    pub rots: i64,
    pub level: i64,
    /// With all that is in it.
    pub weight: i64,
    pub wear: i64,
    pub cost: i64,
    pub rent: i64,
    pub durability: i64,
    pub bulk: i64,
    pub no_loot: i64,
    /// For each of five places what it changes, and by how much.
    pub effects: Vec<[i64; 2]>,
    /// All that somebody can read of it.
    pub texts: Vec<String>,
}

/// Nowhere, or left by somebody who is dead.
pub const LOST: [i64; 2] = [-4, -1];

const TAMED: MonsterFlags = MonsterFlags(
    MonsterFlags::AGGRESSIVE.0
        | MonsterFlags::META_AGG.0
        | MonsterFlags::SENTINEL.0
        | MonsterFlags::GUARDIAN.0,
);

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
    mount: -1,
    leader: -1,
    nature: MonsterFlags(0),
    roams: false,
    gold: 0,
    constitution: 0,
    effects: Vec::new(),
};

/// The kinds of monsters that are here, by their levels and their race. The devils attack whomever they meet.
pub const KINDS: [(MonsterNumber, u8, i16); 4] = [
    (MonsterNumber(1), 1, 0),
    (MonsterNumber(2), 20, DRAGON),
    (MonsterNumber(3), 60, PLANAR),
    (MonsterNumber(4), 125, 0),
];

/// What a shifter melts into, and what they heal in.
pub const POOL: MonsterNumber = MonsterNumber(29901);
pub const COCOON: MonsterNumber = MonsterNumber(29902);
/// The kinds of guards whom others call are here besides: two of Sanctuary, and two of the sultan.
pub const FELLOWS: [MonsterNumber; 4] = [
    MonsterNumber(3060),
    MonsterNumber(3069),
    MonsterNumber(3661),
    MonsterNumber(3682),
];

/// Those who answer the troglodytes.
pub const TROGS: [MonsterNumber; 2] = [MonsterNumber(21114), MonsterNumber(21118)];

// Of race.h. A dragon has no hands. A devil has, and is not built like people.
const PLANAR: i16 = 18;
const DRAGON: i16 = 24;
pub const UNDEAD: i16 = 25;

/// The file that both servers have the kinds of items from.
fn items_file() -> PathBuf {
    repo().join("lib/tinyworld.obj")
}

fn monsters_file() -> PathBuf {
    repo().join("lib/tinyworld.mob")
}

/// This program, which is `drive/spells.c`, with all kinds of items and monsters that there are.
pub fn start(program: &Path) -> Program {
    Program::start(
        Command::new(program)
            .arg(items_file())
            .arg(monsters_file())
            .arg(repo().join("lib")),
    )
}

/// A corpse that lies about in the shipped world.
pub const CORPSE: ItemNumber = ItemNumber(6049);

/// The kinds of items that a spell makes, or asks for: also corpses, stones and all pieces of armor.
const WANTED: [i32; 83] = [
    3012, 3013, 15, 20, 3022, 3032, 3042, 3050, 3052, 4052, 6013, 18950, 18951, 32311, 32312,
    32313, 32314, 32315, 32316, 6705, 6720, 6722, 6778, CORPSE.0, 6824, 21101, 21111, 30205, 5233,
    5230, 5239, 5243, 1, 61, 9, 112, 113, 100, 99, 97, 119, 3895, 6724, 10940, 12819, 19,
    // An apple, which becomes a sample or a ration, and what somebody tans.
    544, 6641, 6642, 6643, 6644, 6645, 6646, 6647, 6648,
    // The bottle of a druid, and what they brew of.
    6649, 8716, 8717, 8718, 8719, 8720, 8721, 8722, 8723, 8724, 8725, 8726, 8727, 8728, 8729, 8730,
    8731, 8732, 8733, 8735, 8736, 8737, 8738, 8739, 8740, 8741, 8742, 8743,
];

const GATE: i32 = MonsterNumber::GATE.0;

/// The shaman and Golgar. They find each other by the names in the file.
pub const IN_THE_CAVE: [MonsterNumber; 2] = [MonsterNumber(21122), MonsterNumber(21124)];

/// The soldier, lieutenant and captain at the outpost.
pub const OUTPOST: [MonsterNumber; 3] = [
    MonsterNumber(21138),
    MonsterNumber(21139),
    MonsterNumber(21140),
];

/// The cave, the outpost, the baker and the Nudge Nudge Guy.
fn named_in_file(kind: MonsterNumber) -> bool {
    IN_THE_CAVE.contains(&kind)
        || OUTPOST.contains(&kind)
        || matches!(kind, MonsterNumber(3001 | 15102 | 21141))
}

/// These can bring another of their own kind. The server needs the
/// kind of each one already here, and how many of it are here.
pub const REPLICANTS: [MonsterNumber; 3] = [
    MonsterNumber(8517),
    MonsterNumber(31500),
    MonsterNumber(31511),
];

/// The kinds of monsters that a spell calls, and what shifters become by themselves.
const CALLED: [i32; 33] = [
    10, 11, 12, 13, 109, 300, 301, 302, 303, 304, 305, 306, 666, 29000, 29001, 29002, 29003, 29004,
    29005, 29006, 29600, 29604, 29606, 29610, 29611, 29612, 29613, 29614, 29615, 29616, GATE,
    POOL.0, COCOON.0,
];

/// All that somebody can become by the spell of mages.
const SHAPES: [RangeInclusive<i32>; 2] = [50..=108, 132..=138];

/// Of these the zones of [`Kinds::Some`] allow so many: things that differ from each other, some with
/// more to lose.
pub const LIMITED: [(ItemNumber, i32); 5] = [
    (ItemNumber(61), 1),
    (ItemNumber(97), 2),
    (ItemNumber(5233), 3),
    (ItemNumber(6778), 4),
    (ItemNumber(6705), 10),
];

/// How many of each kind of the shipped file are among [`Kinds::Some`].
const OF_EACH: usize = 6;

impl Kinds {
    /// All that the game knows then.
    pub fn known(self) -> &'static Definitions {
        static KNOWN: [OnceLock<Definitions>; 4] = [const { OnceLock::new() }; 4];
        KNOWN[self as usize].get_or_init(|| self.load())
    }

    fn load(self) -> Definitions {
        let file = fs::read_to_string(items_file()).unwrap();
        let entries = entries(&file);
        let monsters = fs::read_to_string(monsters_file()).unwrap();
        let called: Vec<(i32, &str)> = { self::entries(&monsters).into_iter() }
            .filter(|(number, _)| {
                let is_a_shape = SHAPES.iter().any(|shapes| shapes.contains(number));
                CALLED.contains(number)
                    || is_a_shape
                    || REPLICANTS.contains(&MonsterNumber(*number))
                    || named_in_file(MonsterNumber(*number))
            })
            .collect();
        match self {
            // No server starts without any.
            Kinds::None => {
                let own = [POOL.0, COCOON.0];
                let own: Vec<_> = { called.into_iter() }
                    .filter(|(number, _)| {
                        own.contains(number)
                            || REPLICANTS.contains(&MonsterNumber(*number))
                            || named_in_file(MonsterNumber(*number))
                    })
                    .collect();
                with_kinds(&own, entries[0].1)
            }
            Kinds::All => with_kinds(&called, &file),
            Kinds::Some | Kinds::NoBottle => {
                let mut left = BTreeMap::new();
                let is_among = |(number, _): &(i32, &str)| {
                    let number = *number;
                    if self == Kinds::NoBottle && number == 6649 {
                        return false;
                    }
                    let kind = Kinds::All.known().items.find(ItemNumber(number));
                    let left = left.entry(kind.unwrap().kind.number()).or_insert(OF_EACH);
                    let is_one = *left > 0;
                    *left = left.saturating_sub(1);
                    is_one || WANTED.contains(&number)
                };
                let some = entries.into_iter().filter(is_among);
                let some: String = some.map(|(_, entry)| entry).collect();
                let mut some = with_kinds(&called, &some);
                let limits = LIMITED.map(|(item, limit)| ZoneCommand {
                    only_after: 0,
                    action: Action::Limit { item, limit },
                });
                some.zones[0].commands.extend(limits);
                some
            }
        }
    }
}

/// What monsters of this race do by themselves here.
fn ways_of(race: i16) -> MonsterFlags {
    match race {
        PLANAR => MonsterFlags::AGGRESSIVE,
        _ => MonsterFlags::default(),
    }
}

/// Each entry begins with # and its number. The file has nothing behind the last one.
fn entries(file: &str) -> Vec<(i32, &str)> {
    let starts = file.match_indices("\n#").map(|(at, _)| at + 1);
    let ends: Vec<usize> = (iter::once(0).chain(starts)).chain([file.len()]).collect();
    let entries = ends.windows(2).map(|ends| &file[ends[0]..ends[1]]);
    let number = |entry: &str| entry[1..].lines().next().unwrap().trim().parse();
    entries
        .map(|entry| (number(entry).unwrap(), entry))
        .collect()
}

/// [`KINDS`], [`FELLOWS`], [`TROGS`], these monsters and these items.
fn with_kinds(monsters: &[(i32, &str)], items: &str) -> Definitions {
    let kind = |(MonsterNumber(number), level, race): (MonsterNumber, u8, i16)| {
        let ways = ways_of(race).0;
        let entry = format!(
            "#{number}\nbody~\na body~\nA body.\n~\n~\n{ways} 0 0 S\n{level} 20 10 1d1+400 1d2+0\n\
                 -1 10 50 {race}\n8 8 0\n"
        );
        (number, entry)
    };
    let fellows = FELLOWS.map(|fellow| (fellow, 30, 0));
    let trogs = TROGS.map(|fellow| (fellow, 30, 37));
    let monsters = monsters
        .iter()
        .map(|(number, entry)| (*number, (*entry).to_owned()));
    // A file of the server has them in this order.
    let kinds: BTreeMap<i32, String> = (KINDS.into_iter().chain(fellows).chain(trogs))
        .map(kind)
        .chain(monsters)
        .collect();
    let kinds: String = kinds.into_values().collect();
    let more = GATES
        .into_iter()
        .chain([HOME_OF_THE_WRAITH, RoomNumber(1414), RoomNumber(1499)]);
    let more = more.map(|room| usize::try_from(room.0).unwrap());
    let goods = Goods {
        items: items.to_owned(),
        ..Goods::default()
    };
    with_rooms(more, &kinds, &goods)
}

fn abilities(numbers: &Numbers) -> [i8; 5] {
    [
        numbers.strength.points,
        numbers.intelligence,
        numbers.wisdom,
        numbers.dexterity,
        numbers.charisma,
    ]
}

impl Person {
    /// The same, but as a monster of this kind.
    pub fn of_kind(self, kind: MonsterNumber) -> Person {
        let mut kinds = Kinds::None.known();
        if kinds.monsters.find(kind).is_none() {
            kinds = Kinds::Some.known();
        }
        let mut world = World::new(kinds.clone());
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
            writes: false,
            is_god: false,
            classes,
            constitution: numbers.constitution,
            abilities: abilities(&numbers),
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
            // What it does by itself is in its kind.
            nature: MonsterFlags::default(),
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
            writes: own.writes,
            classes: own.classes,
            alignment: own.alignment,
            conditions: own.conditions,
            ..self.of_kind(kind)
        }
    }

    /// A monster without a class or a first lesson.
    pub fn is_untaught(&self) -> bool {
        self.is_monster()
            && self.classes.set.0 == 0
            && self.knows.iter().all(|(_, percent)| *percent == 0)
    }

    fn trust(&self) -> i8 {
        match (self.is_god, self.is_lord) {
            (_, true) => 8,
            (true, false) => 1,
            (false, false) => 0,
        }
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

    /// The same as a monster of no kind: it has no class, but its level as that of a warrior.
    pub fn into_monster(self) -> Person {
        Person {
            body: Body::Monster,
            classes: Classes {
                levels: Levels::one(Class::Warrior, self.level()),
                ..Classes::default()
            },
            ..self
        }
    }

    /// The procedure of a monster gives it this class, at its own level.
    pub fn takes_up(&mut self, class: Class) {
        assert!(self.is_monster(), "a player has a level in each class");
        let level = self.level();
        self.classes.set.0 |= 1 << class as u16;
        self.classes.levels.0[class as usize] = level;
    }

    /// How much they weigh, how tall they are and what armor they have. All monsters that are made are
    /// alike in it. The others are the bigger and the easier to hit, the better their constitution is.
    fn build(&self) -> (i32, i32, i16) {
        let constitution = i16::from(self.constitution);
        match self.body {
            Body::OfKind(_) | Body::ShapeOf(_) => (200, 198, 100),
            Body::Monster | Body::Player => (
                i32::from(constitution) * 20,
                i32::from(constitution) * 10,
                constitution * 20 - 200,
            ),
        }
    }

    fn numbers(&self) -> Numbers {
        let (weight, height, armor) = self.build();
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
            weight,
            height,
            armor,
            ..Numbers::default()
        }
    }
}

impl Scene {
    fn has_orc(&self) -> bool {
        self.people
            .iter()
            .any(|is| matches!(is.body, Body::OfKind(MonsterNumber(21141))))
    }
    /// Sets all this up in the C++ server.
    pub fn enter(&self, server: &mut Program) {
        self.things.iter().for_each(Thing::check);
        let mut all = vec![format!(
            "scene {} {} {} {} {} {}",
            self.sector as i32,
            self.flags.0,
            self.sky,
            self.sun,
            u8::from(self.is_dark),
            u8::from(self.snows),
        )];
        if self.has_orc() {
            all.push("outpost".into());
        }
        for room in &self.rooms {
            let (number, sector) = (room.number.0, room.sector as i32);
            let (flags, most) = (room.flags.0, room.most);
            all.push(format!("room {number} {sector} {flags} {most}"));
        }
        all.extend(self.without.map(|room| format!("gone {}", room.0)));
        for door in &self.doors {
            let [from, to] = [door.from.room(), door.to].map(|room| room.0);
            let (way, flags, key) = (door.way.number(), door.flags.0, door.key.0);
            let names = door.names;
            all.push(format!("door {from} {way} {to} {flags} {key} {names}"));
        }
        for person in &self.people {
            let mut line = format!("person {}", person.place.room().0);
            if let Some(file) = person.file {
                write!(line, " named {}", file.name).unwrap();
                if file.full {
                    line += " cannot_save";
                }
            }
            match (person.is_monster(), person.is_god) {
                (true, is_god) => write!(line, " monster {}", u8::from(is_god)).unwrap(),
                (false, _) => write!(line, " trust {}", person.trust()).unwrap(),
            }
            if person.is_shape() {
                line += " shape";
            }
            if let Body::OfKind(kind) = person.body
                && (FELLOWS.contains(&kind) || TROGS.contains(&kind))
            {
                write!(line, " kind {}", kind.0).unwrap();
            }
            if let Body::OfKind(kind) | Body::ShapeOf(kind) = person.body {
                let named = person.is_monster() && named_in_file(kind);
                if REPLICANTS.contains(&kind)
                    || OUTPOST.contains(&kind)
                    || named
                    || kind == MonsterNumber(109)
                {
                    write!(line, " present {} {}", kind.0, u8::from(named)).unwrap();
                }
                let kind = self.kinds.known().monsters.find(kind).unwrap();
                write!(line, " ways {}", kind.flags.0).unwrap();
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
            let (weight, height, armor) = person.build();
            for (what, value) in [
                ("weight", i64::from(weight)),
                ("height", height.into()),
                ("armor", armor.into()),
                ("constitution", person.constitution.into()),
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
                ("frail", person.frail.into()),
                ("gold", person.gold.into()),
                ("writes", person.writes.into()),
                ("away", person.is_away.into()),
                ("affected", person.affected.0.cast_signed()),
                ("more", person.more.0.cast_signed()),
                ("mana", person.mana.into()),
                ("moves", person.moves.into()),
                ("position", person.position as i64),
                ("home", person.home.into()),
                ("chosen", person.chosen.0.cast_signed()),
                ("nature", person.nature.0.cast_signed()),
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
            for (what, whom) in [
                ("follows", person.follows),
                ("fights", person.fights),
                ("rides", person.rides),
                ("hunts", person.hunts),
                ("hates", person.hates),
            ] {
                if let Some(whom) = whom {
                    all.push(format!("{what} {who} {whom}"));
                }
            }
            if person.is_ready {
                all.push(format!("ready {who}"));
            }
            if let Some(position) = person.falls {
                all.push(format!("falls {who} {}", position as i64));
            }
            if person.last_death.is_some() {
                let [class, level, experience] = Took::numbers(person.last_death);
                all.push(format!("died {who} {class} {level} {experience}"));
            }
        }
        for (kind, limit) in LIMITED {
            let limit = match self.kinds {
                Kinds::Some | Kinds::NoBottle => limit,
                Kinds::None | Kinds::All => -1,
            };
            all.push(format!("limit {} {limit}", kind.0));
        }
        // Once all fights have begun.
        let holders = { self.people.iter().enumerate() }.filter(|(_, person)| person.holds);
        all.extend(holders.map(|(who, _)| format!("holds {who}")));
        let hasty = { self.people.iter().enumerate() }.filter(|(_, person)| person.blows != 0);
        all.extend(hasty.map(|(who, person)| format!("blows {who} {}", person.blows)));
        for (which, thing) in self.things.iter().enumerate() {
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
            if let Some(does) = thing.program {
                all.push(format!("program {which} {}", does as u8 + 1));
            }
            if thing.hours != 0 {
                let how = thing.rots.map_or(-1, |how| how as i32);
                all.push(format!("rots {which} {how} {}", thing.hours));
            }
            match thing.died {
                None => {}
                Some(Dead::Monster(kind)) => all.push(format!("dead {which} {}", kind.0)),
                Some(Dead::Player(who)) => all.push(format!("owner {which} {who}")),
                Some(Dead::Away(save)) => {
                    all.push(format!("owner {which} -1"));
                    all.extend(save.map(|is| {
                        let [class, level, experience] = Took::numbers(is.last_death);
                        format!(
                            "away {} {} {} {class} {level} {experience} {}",
                            is.level,
                            is.constitution,
                            is.experience,
                            u8::from(is.is_refused),
                        )
                    }));
                }
            }
            if let Some(left) = thing.left {
                let Left {
                    what,
                    name,
                    level,
                    weight,
                } = left;
                all.push(format!("left {which} {level} {weight} {what} {name}"));
            }
            if let At::Worn(who, slot) = thing.at
                && self.people[who].is_monster()
            {
                all.push(format!("arms {who} {}", slot.number()));
            }
        }
        let omit = match self.kinds {
            Kinds::None => 1,
            Kinds::NoBottle => 2,
            Kinds::All | Kinds::Some => 0,
        };
        all.push(format!("unknown {omit}"));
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

    /// This one types `return` in the C++ server.
    pub fn server_returns(&self, server: &mut Program, who: usize) -> Seen {
        self.enter(server);
        let kind = match self.people[who].body {
            Body::OfKind(kind) | Body::ShapeOf(kind) => kind,
            Body::Monster | Body::Player => MONSTER,
        };
        let (seen, _) = Seen::read(&server.lines(&format!("returns {who} {kind}")));
        seen
    }

    /// The same with `game::shapes`.
    pub fn ours_returns(&self, who: usize) -> Seen {
        let mut ours = Ours::new(self, 0);
        let body = ours.ids[who];
        shapes::come_back(&mut ours, body);
        // A borrowed monster is still there, without the god.
        ours.comes_home(who);
        ours.seen()
    }

    /// The first one was hurt so much by this in the C++ server, and what they have may break.
    pub fn server_suffers(
        &self,
        server: &mut Program,
        with: Means,
        damage: i32,
        duels: Duels,
        seed: u64,
    ) -> (Seen, Vec<String>) {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        let (with, duels) = (with.number(), duels as i32);
        Seen::read(&server.lines(&format!("suffers 0 {with} {damage} {duels}")))
    }

    /// The same with `game::scraps`.
    pub fn ours_suffers(&self, with: Means, damage: i32, duels: Duels, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        ours.world.allow_duels(duels);
        let who = ours.ids[0];
        scraps::falls_on(&mut ours, who, with, damage);
        ours.seen()
    }

    /// The hour or the round of what somebody is under is over in the C++ server.
    pub fn server_passes(&self, server: &mut Program, over: &Passes, seed: u64) -> Seen {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        let Passes { who, of, by, .. } = over;
        let (of, by) = (of.number(), by.map_or(-1, |by| by as i32));
        let (bonus, is_a_stun) = (over.bonus, i32::from(over.is_a_stun));
        let request = format!("passes {who} {of} {by} {bonus} {is_a_stun}");
        let (mut seen, _) = Seen::read(&server.lines(&request));
        // `fight::begin` itself runs here, and not the note that a spell makes of it. That they fight
        // is in `Seen::fights`.
        (seen.events).retain(|event| !matches!(event, Event::Attacked { .. }));
        seen
    }

    /// The same with `game::effects`.
    pub fn ours_passes(&self, over: &Passes, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        let who = ours.ids[over.who];
        let effects = ours.world.character(who).unwrap().causes().effects();
        let mut of_it = (effects.list().iter())
            .filter(|(_, effect)| usize::try_from(effect.of) == Ok(over.of.number().into()));
        let (mut id, mut effect) = *of_it.next().expect("they are under it");
        if effect.lasts == Lasts::Hours {
            // It is the newest, so it is so again.
            (effect.caster, effect.bonus) = (over.by.map(|by| ours.ids[by]), over.bonus);
            if over.is_a_stun {
                effect.lasts = Lasts::Rounds;
            }
            let mut effects = ours.world.effects_mut(who).unwrap();
            assert!(effects.end(id));
            id = effects.begin_raw_for_conformance(effect);
            if over.is_a_stun {
                assert!(ours.world.stun(who));
            }
        }
        let timer = timer_of(who, id, &mut Heart::start(NOW), &mut ours.world);
        due::goes_off(&mut ours, timer.expect("each effect has one"));
        ours.seen()
    }

    /// The actual opponents and the number used for a blow, after the rescue, after one leaves,
    /// with just one left and after the rescuer goes back into their own body.
    /// A god in another room reads only the program log at each of these steps.
    pub fn after_rescue(
        mut self,
        first: usize,
        leaves: usize,
    ) -> ([(usize, usize); 4], [String; 4]) {
        let reader = self.people.len();
        let mut listener = somebody();
        listener.is_god = true;
        listener.place = Place::Far;
        self.people.push(listener);
        let mut ours = Ours::with_fights(&self, 0, FightDriver::Combat { reader });
        let read = |ours: &mut Ours<'_>| {
            ours.happens(None);
            let mut heard = String::new();
            for event in ours.events.drain(..) {
                if let Event::Reads { who, text } = event
                    && who == reader as i64
                {
                    heard += &text;
                }
            }
            heard
        };
        ours.reads("hrescue");
        let rescuer = ours.ids[0];
        let counts = |world: &World, who| (world.attackers(who).count(), world.attacker_count(who));
        let before = counts(&ours.world, rescuer);
        let high = read(&mut ours);
        let departing = ours.ids[leaves];
        game::leaving::leaves(&mut ours, game::leaving::Leaver::Monster(departing)).unwrap();
        assert!(ours.world.character(departing).is_none());
        let after = counts(&ours.world, rescuer);
        let gone = read(&mut ours);
        for at in first + 1..leaves {
            let enemy = ours.ids[at];
            assert_eq!(ours.world.opponent(enemy), Some(rescuer));
            game::fight::stop(&mut ours, enemy);
            assert!(ours.world.opponent(enemy).is_none());
        }
        let last = counts(&ours.world, rescuer);
        let one = read(&mut ours);
        let own = ours.owns[0];
        shapes::come_back(&mut ours, rescuer);
        assert!(ours.world.character(rescuer).is_none());
        assert!(ours.world.attackers(rescuer).next().is_none());
        let passed = counts(&ours.world, own);
        assert_eq!(
            ours.world.opponent(ours.ids[first]),
            (passed.0 == 1).then_some(own)
        );
        let low = read(&mut ours);
        ([before, after, last, passed], [high, gone, one, low])
    }

    /// The same with `game::commands`, `game::spells` and `game::skills`.
    pub fn ours_reads(&self, line: &str, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        ours.reads(line);
        ours.seen()
    }

    /// One search leaves a trail and the next gives it up. Check the trail
    /// itself as well as what the hunter reads after each command.
    pub fn loses_trail(
        &self,
        server: &mut Program,
        first: &str,
        quarry: usize,
        second: &str,
    ) -> [Seen; 2] {
        let (found, _) = self.server_reads(server, first, 0);
        let mut ours = Ours::new(self, 0);
        let hunter = ours.ids[0];
        ours.reads(first);
        assert_eq!(ours.seen(), found, "{first}");
        let hunt = ours.world.hunt_of(hunter).expect("a first trail");
        assert_eq!(
            hunt.trail().goal().quarry,
            Quarry::Somebody(ours.ids[quarry])
        );

        let (lost, _) = Seen::read(&server.lines(&format!("loses_trail {quarry} {second}")));
        ours.reads(second);
        assert_eq!(ours.seen(), lost, "{second}");
        assert!(ours.world.hunt_of(hunter).is_none());
        [found, lost]
    }

    /// The first one types one line after the other in the C++ server. What came of each, in the
    /// scene as the one before has left it.
    pub fn server_reads_all(&self, server: &mut Program, lines: &[String], seed: u64) -> Vec<Seen> {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        let read = |line| Seen::read(&server.lines(&format!("types {line}"))).0;
        lines.iter().map(read).collect()
    }

    /// One thing after the other in the C++ server, and what came of each, as long as the first one is there.
    pub fn server_goes_on(&self, server: &mut Program, all: &[Next], seed: u64) -> Vec<Seen> {
        self.enter(server);
        server.tell(&format!("seed {seed}"));
        let mut seen = Vec::new();
        for next in all {
            let request = match next {
                Next::Cast { by, spell, on } => format!(
                    "other_spell {by} {} 1 {} {on} -1",
                    spell.number(),
                    Source::Spell as i32
                ),
                Next::Types(line) => format!("types {line}"),
                Next::AlsoTypes(who, line) => format!("also_types {who} {line}"),
                Next::Dies(who) => format!("dies {who}"),
                Next::Pulses(pulses) => format!("pulses {pulses}"),
                Next::Second => "second".to_owned(),
                Next::GoesTo(who, place) => {
                    server.tell(&format!("goes_to {who} {}", place.room().0));
                    continue;
                }
                Next::Rebuild | Next::Rezone => {
                    let what = if *next == Next::Rebuild {
                        "rebuild"
                    } else {
                        "rezone"
                    };
                    server.tell(what);
                    continue;
                }
            };
            seen.push(Seen::read(&server.lines(&request)).0);
            if is_over(&seen) {
                break;
            }
        }
        seen
    }

    /// The same with `game`.
    pub fn ours_goes_on(&self, all: &[Next], seed: u64) -> Vec<Seen> {
        let mut ours = Ours::new(self, seed);
        let mut heart = Heart::start(NOW);
        let mut seen = Vec::new();
        for next in all {
            match next {
                Next::Cast { by, spell, on } => {
                    let working = Working {
                        caster: ours.ids[*by],
                        on: Some(Goal::Somebody(ours.ids[*on])),
                        spell: *spell,
                        level: 1,
                        source: Source::Spell,
                    };
                    let _ = work(&mut ours, working);
                }
                Next::Types(line) => ours.reads(line),
                Next::AlsoTypes(who, line) => ours.reads_as(*who, line),
                Next::Dies(who) => {
                    let _ = ours.falls(ours.ids[*who]);
                }
                Next::Pulses(pulses) => (0..*pulses).for_each(|_| ours.pulse(&mut heart)),
                Next::Second => {
                    heart.hears(&mut ours.world);
                    ours.now.0 += 1;
                    ours.pulse(&mut heart);
                }
                Next::GoesTo(who, place) => {
                    let room = ours.world.find_room(place.room()).unwrap();
                    let _ = ours.world.enter(ours.ids[*who], room).unwrap();
                    continue;
                }
                Next::Rebuild => {
                    let here = ours.world.find_room(Place::Here.room()).unwrap();
                    let room = ours.world.remove_room(here).unwrap();
                    assert_ne!(ours.world.enter_room(room).unwrap(), here);
                    continue;
                }
                Next::Rezone => {
                    let here = ours.world.find_room(Place::Here.room()).unwrap();
                    let far = ours.world.find_room(Place::Far.room()).unwrap();
                    let zone = ours.world.room(far).unwrap().zone;
                    ours.world.room_mut(here).unwrap().zone = zone;
                    continue;
                }
            }
            seen.push(ours.seen());
            if is_over(&seen) {
                break;
            }
        }
        seen
    }

    /// The same with `game::commands` and what they are for.
    pub fn ours_reads_all(&self, lines: &[String], seed: u64) -> Vec<Seen> {
        let mut ours = Ours::new(self, seed);
        let read = |line: &String| {
            ours.reads(line);
            ours.seen()
        };
        lines.iter().map(read).collect()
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
        server_turn(server, 0, MonsterNumber(kind), seed)
    }

    /// The same in Rust. None if a choice had no action. The comparison rejects this.
    pub fn ours_turns(&self, kind: MonsterNumber, seed: u64) -> Option<(Seen, bool)> {
        Ours::new(self, seed).turn(kind)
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
        Ours::new(self, spell.seed).casts(spell)
    }
}

impl Ours<'_> {
    fn casts(&mut self, spell: &Cast) -> Seen {
        let ours = self;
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
        let fate = work(ours, working);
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
    /// What actually reached this character, in order, including text before
    /// and after a blow. The separate list of original messages has no recipients.
    pub fn read_by(&self, reader: i64) -> String {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Reads { who, text } if *who == reader => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The second is what the function of the spell said, as it stands there.
    fn read(lines: &[String]) -> (Seen, Vec<String>) {
        let mut said = Vec::new();
        let mut seen = Seen {
            events: Vec::new(),
            people: Vec::new(),
            things: Vec::new(),
            built: Vec::new(),
            doors: Vec::new(),
            sky: 0,
            charges: Vec::new(),
            absorbing: None,
            held: Vec::new(),
            rites: Vec::new(),
            ready: Vec::new(),
            probes: Vec::new(),
            players: Vec::new(),
            known: Vec::new(),
            drawn: 0,
            fights: Vec::new(),
            holds: Vec::new(),
            blows: Vec::new(),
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
                "log" => (seen.events).push(Event::Logged(text(words[0]))),
                "aura" => seen.events.push(Event::Aura {
                    by: number(0),
                    who: number(1),
                    points: number(2),
                    with: number(3),
                }),
                "obeys" => seen.events.push(Event::Obeys {
                    who: number(0),
                    line: text(words[1]),
                }),
                "hurt" => seen.events.push(Event::Hurt {
                    by: number(0),
                    who: number(1),
                    points: number(2),
                    with: number(3),
                    mana: number(4),
                }),
                "hits" => seen.events.push(Event::Struck {
                    by: number(0),
                    who: number(1),
                    with: number(2),
                }),
                "reaches" => seen.events.push(Event::Reaches {
                    by: number(0),
                    who: number(1),
                    thing: number(2),
                    way: number(3),
                    rooms: number(4),
                    waits: number(5),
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
                "shown" => seen.events.push(Event::Shown {
                    by: number(0),
                    who: number(1),
                    points: number(2),
                    with: number(3),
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
                "keeps" => seen.events.push(Event::Kept {
                    level: number(0),
                    experience: number(1),
                    class: number(2),
                }),
                "handled" => seen.events.push(Event::Handled {
                    thing: number(0),
                    who: number(1),
                    how: match number(2) {
                        0 => Handled::Worn,
                        1 => Handled::Removed,
                        2 => Handled::Taken,
                        3 => Handled::Dropped,
                        _ => unreachable!("no other trigger here"),
                    },
                }),
                "pushed" => seen.events.push(Event::Pushed {
                    who: number(0),
                    way: number(1),
                }),
                "scries" => seen.events.push(Event::Scries {
                    who: number(0),
                    room: number(1),
                }),
                "walk" => seen.events.push(Event::Walks {
                    who: number(0),
                    way: number(1),
                }),
                "looks" => seen.events.push(Event::Looks { who: number(0) }),
                "trapped" => seen.events.push(Event::Trapped { who: number(0) }),
                "flees" => seen.events.push(Event::Flees { who: number(0) }),
                "says" => seen.events.push(Event::Says(text(words[0]))),
                "thing" => seen.things.push(ThingAfter {
                    at: [number(0), number(1)],
                    behind: number(2),
                    number: number(3),
                    kind: number(4),
                    flags: ItemFlags(words[5].parse().unwrap()),
                    values: (6..10).map(number).collect(),
                    beat: number(10),
                    hours: number(11),
                    rots: number(12),
                    level: number(13),
                    weight: number(14),
                    wear: number(15),
                    cost: number(16),
                    rent: number(17),
                    durability: number(18),
                    bulk: number(19),
                    no_loot: number(20),
                    effects: (21..words.len())
                        .step_by(2)
                        .map(|on| [number(on), number(on + 1)])
                        .collect(),
                    texts: Vec::new(),
                }),
                "text" => seen.things.last_mut().unwrap().texts.push(text(rest)),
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
                    mount: number(15),
                    leader: number(16),
                    nature: MonsterFlags(words[17].parse().unwrap()),
                    roams: number(18) != 0,
                    gold: number(19),
                    constitution: number(20),
                    effects: numbers(&words[21..].join(" "))
                        .chunks(11)
                        .map(|effect| effect.try_into().unwrap())
                        .collect(),
                }),
                "charge" => seen.charges.push((number(0), number(1), number(2))),
                "absorbing" => seen.absorbing = Some((number(0) != 0, number(1))),
                "held" => seen.held.push((number(0), number(1) != 0)),
                "rite" => seen.rites.push(number(0)),
                "ready" => seen.ready.push(number(0).try_into().unwrap()),
                "probe" => seen.probes.push((number(0), number(1))),
                "player" => seen.players.push(numbers(rest)),
                "knows" => seen.known.push([number(0), number(1), number(2)]),
                "door" => seen.doors.push([0, 1, 2].map(number)),
                "sky" => seen.sky = number(0),
                "built" => seen.built.push(Built {
                    kind: number(0),
                    level: number(1),
                    most_hit_points: number(2),
                    race: number(3),
                    sex: number(4),
                    to_hit: number(5),
                    to_damage: number(6),
                    dice: number(7),
                    sides: number(8),
                    blows: number(9),
                    armor: number(10),
                    abilities: (11..19).map(number).collect(),
                    most_mana: number(19),
                    most_moves: number(20),
                    years: number(21),
                    classes: number(22),
                    names: text(words[23]),
                    looks: text(words[24]),
                }),
                "fights" => seen.fights.push((number(0), number(1))),
                "holds" => seen.holds.push((number(0), number(1))),
                "blows" => seen.blows.push((number(0), number(1))),
                "drawn" => seen.drawn = number(0).try_into().unwrap(),
                _ => panic!("what is {line}?"),
            }
        }
        seen.rites.sort_unstable();
        (seen, said)
    }
}

fn server_turn(
    server: &mut Program,
    actor: usize,
    MonsterNumber(kind): MonsterNumber,
    seed: u64,
) -> (Seen, bool) {
    server.tell(&format!("seed {seed}"));
    turn_result(server, &format!("turns {kind} {actor}"))
}

fn turn_result(server: &mut Program, command: &str) -> (Seen, bool) {
    let lines = server.lines(command);
    let (last, lines) = lines.split_last().expect("an answer");
    let is_all = match last.as_str() {
        "all 1" => true,
        "all 0" => false,
        _ => panic!("what is {last}?"),
    };
    (Seen::read(lines).0, is_all)
}

impl Ours<'_> {
    fn turn(&mut self, kind: MonsterNumber) -> Option<(Seen, bool)> {
        // Whoever is gone by then had a turn.
        let is_all = match procedures::as_listed(self, kind) {
            Ok(Procedure::Everything(_)) | Err(Gone) => true,
            Ok(Procedure::GoesOn(_)) => false,
            Ok(Procedure::Missing) => unreachable!("it has one"),
        };
        self.can_all.then(|| {
            let who = self.player();
            let mut seen = self.seen();
            use procedures::Compiled::{Cityguard, Flame, Jabberwocky};
            let lessons: &[Skill] = match procedures::listed(kind) {
                Some(Cityguard) => &[Skill::Rescue],
                Some(Flame | Jabberwocky) => {
                    &[Skill::Berserk, Skill::Bash, Skill::Disarm, Skill::Kick]
                }
                _ => &[],
            };
            if self.world.character(who).is_some() {
                for &skill in lessons {
                    let learned = self.world.learned_of(who, skill);
                    seen.known
                        .push([self.number(who), skill.number().into(), learned.0.into()]);
                }
            }
            (seen, is_all)
        })
    }
}

/// A sequence of turns on both sides, with the same people and things
/// throughout. The random stream alone starts afresh on each turn.
pub struct Turns<'a> {
    server: Program,
    ours: Ours<'a>,
}

fn add_outpost(world: &mut World) {
    world.makes_a_room(RoomNumber::VOID).unwrap();
    for number in 21277..=21335 {
        world.makes_a_room(RoomNumber(number)).unwrap();
    }
}

fn room_trail(world: &World, id: CharacterId) -> (Option<RoomNumber>, i16) {
    let trail = world.hunt_of(id).map(|hunt| {
        let Quarry::Room(room) = hunt.trail().goal().quarry else {
            panic!("no room at the end of the trail")
        };
        (world.room(room).unwrap().number(), hunt.patience())
    });
    trail.map_or((None, 0), |(to, left)| (Some(to), left))
}

impl<'a> Turns<'a> {
    /// The outpost and the Void. The first number in the
    /// captain's range has no room in the world of the game.
    pub fn outpost(&mut self) {
        self.server.tell("outpost");
        add_outpost(&mut self.ours.world);
    }

    /// The first one is Lattimore. Compare the commands' witnesses,
    /// items, saving and draws at the same boundary as a turn.
    pub fn gift(&mut self, from: usize, words: &str) -> (Seen, bool) {
        const GIVE: game::commands::CommandNumber = game::commands::CommandNumber::of("give");
        self.server.tell("seed 1");
        let answer = turn_result(&mut self.server, &format!("gift {from} {words}"));
        let [orc, giver] = [0, from].map(|i| self.ours.ids[i]);
        self.ours.typing = from;
        self.ours.random = Seeded::new(1);
        let taken =
            game::monsters::lattimore::command(&mut self.ours, orc, giver, GIVE, words.as_bytes());
        assert!(
            self.ours.can_all && answer == (self.ours.seen(), taken),
            "the orc's gift"
        );
        answer
    }

    /// End the scene by removing its one unclaimed item by name.
    pub fn removes_unclaimed(mut self, from: usize, name: &[u8]) {
        use game::find::{self, Things, Wanted};

        let who = self.ours.ids[from];
        let found = |among| find::item(&self.ours, who, Wanted::read(name), among);
        assert!(found(Things::AtHand).is_none());
        let item = found(Things::Anywhere).unwrap();
        let world = &mut self.ours.world;
        assert!(world.for_sale().is_none());
        let number = world.item(item).unwrap().number();
        assert_eq!(world.item_count(number).unwrap().in_game, 1);
        assert!(world.remove_item(item).is_some());
        assert_eq!(world.item_count(number).unwrap().in_game, 0);
        assert_eq!(world.check(), Vec::<String>::new());
    }

    /// The record itself never goes on the wire. The duty number
    /// on the sheet tells whether there is one.
    pub fn orc(&mut self) -> (bool, Option<RoomNumber>, String) {
        let actor = self.ours.ids[0];
        let world = &self.ours.world;
        let remembers = match procedures::action_number(world, actor) {
            None => true,
            Some(0) => false,
            _ => panic!("the orc has no other job"),
        };
        let (to, left) = room_trail(world, actor);
        let mut line = format!(
            "{} {} {left} /",
            u8::from(remembers),
            to.map_or(-1, |n| n.0)
        );
        let looks = world.character(actor).unwrap().about().long_description();
        for byte in looks {
            write!(line, "{byte:02x}").unwrap();
        }
        assert!(
            self.server.ask("orc") == line,
            "the orc, his way and his memory"
        );
        (remembers, to, String::from_utf8_lossy(looks).into_owned())
    }

    /// Only a small number is a step in the patter.
    pub fn nudging(&mut self) -> i32 {
        let number = procedures::action_number(&self.ours.world, self.ours.ids[0]).unwrap();
        assert_eq!(self.server.ask("nudging"), number.to_string());
        number
    }

    /// The leader has left him. Nobody moves or dies in the scene.
    pub fn loses_leader(&mut self) {
        let (seen, _) = turn_result(&mut self.server, "loses_leader");
        self.ours.random = Seeded::new(1);
        let id = self.ours.ids[0];
        game::following::stop(&mut self.ours, id);
        assert!(self.ours.seen() == seen, "end of a following");
    }

    /// The hour in the game. These are turns of a procedure, with
    /// the change of hour and the journey between turns supplied.
    pub fn hour(&mut self, hour: u8) {
        assert!(hour < 24);
        self.server.tell(&format!("hour {hour}"));
        self.ours.hour = hour;
    }

    /// The person arrives, and the trip is over on both sides.
    pub fn arrives(&mut self, who: usize, room: RoomNumber) {
        self.server.tell(&format!("arrives {who} {}", room.0));
        let id = self.ours.ids[who];
        let world = &mut self.ours.world;
        let to = world.find_room(room).unwrap();
        game::hunt::end(world, id, game::hunt::End::Tracking);
        let _ = world.enter(id, to).unwrap();
    }

    /// The way may cross a zone boundary, a closed door or both.
    pub fn exit(
        &mut self,
        from: RoomNumber,
        way: Direction,
        to: RoomNumber,
        flags: game::world::flags::DoorFlags,
    ) {
        self.server.tell(&format!(
            "door {} {} {} {} -1 gate",
            from.0,
            way.number(),
            to.0,
            flags.0
        ));
        let world = &mut self.ours.world;
        let from = world.find_room(from).unwrap();
        world.room_mut(from).unwrap().exits[way] = Some(Exit {
            description: "".into(),
            keyword: "gate".into(),
            flags,
            key: ItemNumber::NONE,
            to,
        });
    }

    /// The elf's task, and the destination of a trail if there is one.
    pub fn delivery(
        &mut self,
        who: usize,
    ) -> (game::world::live::Delivery, RoomNumber, Option<RoomNumber>) {
        let id = self.ours.ids[who];
        let world = &self.ours.world;
        let job = world.delivery_of(id).unwrap();
        let room = world.room(world.room_of(id).unwrap()).unwrap().number();
        let number = procedures::action_number(world, id).expect("a delivery has a number");
        let (trail, left) = room_trail(world, id);
        let to = trail.map_or(-1, |to| to.0);
        let answer = self.server.ask(&format!("delivery {who}"));
        assert_eq!(answer, format!("{number} {} {to} {left}", room.0));
        (job, room, trail)
    }

    /// Lay out the same scene again. As with Scene::enter, this
    /// leaves any static memory of the procedure itself in place.
    pub fn reset(&mut self) {
        let scene = self.ours.scene;
        scene.enter(&mut self.server);
        self.ours = Ours::new(scene, 0);
    }

    /// The marks the hunter can see after this turn, also after a pardon.
    pub fn marks<const N: usize>(&mut self, players: [usize; N]) -> [bool; N] {
        let mut line = String::from("marks");
        let marked = players.map(|i| {
            write!(line, " {i}").unwrap();
            let id = self.ours.ids[i];
            self.ours.world.has_chosen(id, PlayerFlags::PKILLER)
        });
        let digits = marked.map(|yes| if yes { b'1' } else { b'0' });
        assert_eq!(self.server.ask(&line).as_bytes(), digits.as_slice());
        marked
    }

    /// The player gets, or loses, the mark of a killer.
    pub fn marked(&mut self, who: usize, yes: bool) {
        self.server
            .tell(&format!("marked {who} {}", i32::from(yes)));
        let id = self.ours.ids[who];
        assert!(self.ours.world.choose(id, PlayerFlags::PKILLER, yes));
    }

    /// Blast is the last thing an eye tyrant forgets. Even a
    /// monster that has forgotten it can keep its space for skills.
    pub fn blast_of(&mut self, who: usize) -> (bool, u16, u8, u8) {
        let id = self.ours.ids[who];
        let world = &self.ours.world;
        let classes = world.classes_of(id).expect("still there");
        let space = world.can_know(id);
        let set = classes.set.0;
        let level = classes.levels.of(Class::Psionicist);
        let blast = world.learned_of(id, Skill::Blast).0;
        let answer = self.server.ask(&format!("blast {who}"));
        assert_eq!(answer, format!("{} {set} {level} {blast}", u8::from(space)));
        (space, set, level, blast)
    }

    /// The bounty hunter is on somebody's trail, or none.
    pub fn sought(&mut self, who: usize) -> Option<usize> {
        let answer = self
            .server
            .ask(&format!("sought {who}"))
            .parse::<i64>()
            .unwrap();
        let hunter = self.ours.ids[who];
        let ours = self.ours.world.hunt_of(hunter).map(|hunt| {
            let Quarry::Somebody(whom) = hunt.trail().goal().quarry else {
                panic!("no person on the trail")
            };
            self.ours.number(whom)
        });
        assert_eq!(ours, (answer >= 0).then_some(answer));
        ours.map(|n| usize::try_from(n).expect("a person in this scene"))
    }

    /// The spell and the next turn share the same world, including every
    /// new monster and everything it took.
    pub fn after_spell(scene: &'a Scene, mut server: Program, spell: &Cast) -> (Self, Seen) {
        let (seen, _) = scene.server(&mut server, spell);
        let mut ours = Ours::new(scene, spell.seed);
        assert!(seen == ours.casts(spell), "the spell before the first turn");
        (Self { server, ours }, seen)
    }

    pub fn new(scene: &'a Scene, mut server: Program) -> Self {
        scene.enter(&mut server);
        Self {
            server,
            ours: Ours::new(scene, 0),
        }
    }

    /// Somebody begins a hunt. Even where there is no trail, this
    /// leaves them with an idea of how long they would follow one.
    pub fn hunts(&mut self, who: usize, whom: usize) {
        self.server.tell(&format!("start_hunt {who} {whom}"));
        let [one, other] = [who, whom].map(|i| self.ours.ids[i]);
        game::hunt::begin(&mut self.ours, one, other);
    }

    /// The first person types in the scene as the previous turn left it.
    pub fn reads(&mut self, line: &str) {
        let (seen, _) = Seen::read(&self.server.lines(&format!("types {line}")));
        self.ours.reads(line);
        assert!(self.ours.seen() == seen, "different replies after a turn");
    }

    pub fn left_on_trail(&mut self, who: usize) -> Option<i16> {
        let reply = self.server.ask(&format!("left_on_trail {who}"));
        let left = reply.parse::<i16>().unwrap();
        let our = self
            .ours
            .world
            .hunt_of(self.ours.ids[who])
            .map(|hunt| hunt.patience());
        assert_eq!(our, (left >= 0).then_some(left));
        our
    }

    pub fn acts(&mut self, actor: usize, kind: MonsterNumber, seed: u64) -> (Seen, bool) {
        let theirs = server_turn(&mut self.server, actor, kind, seed);
        self.ours.typing = actor;
        self.ours.random = Seeded::new(seed);
        let ours = self.ours.turn(kind).expect("a known procedure");
        assert!(
            theirs == ours,
            "different turns for monster {kind} at {actor} with seed {seed}"
        );
        theirs
    }
}

/// Match how the reference driver handles a request to start a fight.
#[derive(Clone, Copy)]
enum FightDriver {
    /// spells.c records the request and updates the opponent, count and position.
    Spells,
    /// combat.c runs set_fighting, including what the distant god hears.
    Combat { reader: usize },
}

/// The scene in a [`World`], and what `game::spells` asks of the rest of the game.
struct Ours<'a> {
    scene: &'a Scene,
    fights: FightDriver,
    now: UnixTime,
    world: World,
    ids: Vec<CharacterId>,
    /// The own body of each, which is another one for whoever is in a monster.
    owns: Vec<CharacterId>,
    /// Who is typing now, and whose rights count.
    typing: usize,
    whose: Whose,
    things: Vec<ItemId>,
    corpses: Vec<ItemId>,
    /// What each has read since the last event.
    read: Vec<String>,
    flees: Vec<bool>,
    shields: Vec<Shield>,
    random: Seeded,
    events: Vec<Event>,
    waits: Waits,
    sky: Sky,
    hour: u8,
    /// Nothing has been missing so far of what a monster has chosen.
    can_all: bool,
    /// The first one talks somebody into something, which is told and not done.
    suggests: bool,
}

/// A real `probe` with one failed attempt to help. The pulse driver
/// can now try again, take either party away or replace the room.
pub struct Probe(Ours<'static>);

impl Probe {
    /// Also driven against skills.c in `probing`.
    pub fn field() -> &'static Scene {
        static FIELD: OnceLock<Scene> = OnceLock::new();
        FIELD.get_or_init(|| {
            let mut psi = somebody();
            psi.is_also(Class::Psionicist, 15);
            psi.knows = vec![(Skill::Probe, 90)];
            psi.mana = 30;
            let mut other = psi.clone();
            other.is_also(Class::Psionicist, 115);
            other.mana = 45;
            let mut target = somebody();
            target.is_also(Class::Warrior, 15);
            target.nature = MonsterFlags::WIMPY;
            target.experience = 3_000_000_001;
            psi.hit_points = 300_000_000;
            in_a_field(vec![psi, other, target.into_monster()])
        })
    }

    pub fn waiting() -> Self {
        let mut stage = Ours::new(Self::field(), 88);
        stage.reads("probe person2");
        assert_eq!(stage.world.probes(stage.ids[0]), Some(stage.ids[2]));
        stage.reads_as(1, "probe");
        let seen = stage.seen();
        assert_eq!(seen.probes, [(0, 2)]);
        for psi in &seen.people[..2] {
            assert_eq!((psi.mana, psi.waits), (30, 0));
        }

        // Their absence from the room never ends the first psi's wait.
        let far = stage.world.find_room(Place::Far.room()).unwrap();
        for who in &stage.ids[1..3] {
            let _ = stage.world.enter(*who, far).unwrap();
        }
        Self(stage)
    }

    pub fn who(&self) -> CharacterId {
        self.0.ids[0]
    }

    pub fn world(&mut self) -> &mut World {
        &mut self.0.world
    }

    pub fn lose_target(&mut self) {
        let target = self.0.ids[2];
        assert_eq!(self.0.falls(target), Fate::Died);
    }

    pub fn retry(&mut self, alone: bool) {
        let stage = &mut self.0;
        if alone {
            // The mistake in `probe_without_help`.
            stage.reads("probe");
            return;
        }
        let here = stage.world.room_of(stage.ids[0]).unwrap();
        let _ = stage.world.enter(stage.ids[1], here).unwrap();
        stage.reads_as(1, "probe");
        // The original room can be gone now, so do not ask for its exits.
        stage.waits.take(&mut stage.world);
        for &who in &stage.ids[..2] {
            let mana = stage.world.character(who).unwrap().energy().mana();
            assert_eq!((mana, stage.waits.of(&stage.world, who, true)), (-30, 24));
        }
    }
}

/// A single god with a fire aura. The timer driver can remove the room,
/// drop the aura or take the caster away before handing a beat back.
pub struct FireAura {
    stage: Ours<'static>,
    finished: u32,
}

impl FireAura {
    /// The first beat in a walk will be the one that costs mana.
    pub fn lit(heart: &mut Heart<Timer>) -> Self {
        static FIELD: OnceLock<Scene> = OnceLock::new();
        let scene = FIELD.get_or_init(|| {
            let mut one = somebody();
            one.is_god = true;
            one.is_also(Class::Paladin, 60);
            one.knows = vec![(Skill::Aura, 100)];
            let mut scene = in_a_field(vec![one]);
            scene.kinds = Kinds::None;
            scene
        });
        let mut stage = Ours::new(scene, 4);
        stage.reads("aura fire");
        let who = stage.ids[0];
        assert!(stage.world.has_aura(who, Aura::Fire));
        let mut fire = Self { stage, finished: 0 };
        for _ in 0..2 {
            let beat = fire.begin(heart);
            fire.finish(beat);
            while let Some(due) = heart.next(fire.world()) {
                assert!(matches!(due, Due::Phase(_)));
            }
        }
        fire
    }

    pub fn who(&self) -> CharacterId {
        self.stage.ids[0]
    }

    pub fn world(&mut self) -> &mut World {
        &mut self.stage.world
    }

    /// The actual delay and the handover from the timer to the spell.
    pub fn begin(&mut self, heart: &mut Heart<Timer>) -> Beat {
        for pulse in 1..=20 {
            heart.begin(NOW);
            while let Some(due) = heart.next(self.world()) {
                if let Due::Timer {
                    what: Timer::Rite(rite),
                    ..
                } = due
                {
                    assert_eq!(pulse, 20);
                    let Some(game::world::live::Acting::Aura(beat)) =
                        together::goes_on(&mut self.stage, rite)
                    else {
                        panic!("expected the fire aura")
                    };
                    return beat;
                }
            }
        }
        panic!("no fire aura after twenty pulses")
    }

    /// Even a beat interrupted by cancellation is returned to the spell.
    pub fn finish(&mut self, beat: Beat) {
        let who = self.who();
        let live = self.world().has_aura(who, Aura::Fire);
        let mana = |world: &World| world.character(who).map(|is| is.energy().mana());
        let before = mana(self.world());
        auras::goes_on(&mut self.stage, beat);
        if live {
            self.finished += 1;
        }
        let cost = if live && self.finished.is_multiple_of(3) {
            5
        } else {
            0
        };
        assert_eq!(mana(self.world()), before.map(|left| left - cost));
    }
}

/// As `SKY_*` in structs.h count them.
pub const SKIES: [Sky; 4] = [Sky::Cloudless, Sky::Cloudy, Sky::Raining, Sky::Lightning];

/// Somebody has to be in a monster that types something: a god of this trust, whose own body is nowhere.
const BEHIND_A_MONSTER: i8 = 9;

impl<'a> Ours<'a> {
    fn new(scene: &'a Scene, seed: u64) -> Ours<'a> {
        Ours::with_fights(scene, seed, FightDriver::Spells)
    }

    fn with_fights(scene: &'a Scene, seed: u64, fights: FightDriver) -> Ours<'a> {
        let mut world = World::new(scene.kinds.known().clone());
        if scene.has_orc() {
            add_outpost(&mut world);
        }
        // The driver leaves PKILLABLE at 0.
        world.allow_duels(Duels::Off);
        let room = |world: &World, place: Place| world.find_room(place.room()).unwrap();
        let here = room(&world, Place::Here);
        let here = world.room_mut(here).unwrap();
        here.sector = scene.sector.into();
        here.flags = scene.flags;
        for other in &scene.rooms {
            let room = world.find_room(other.number).unwrap();
            let room = world.room_mut(room).unwrap();
            (room.sector, room.flags) = (other.sector.into(), other.flags);
            room.most_monsters = Some(other.most);
        }
        for door in &scene.doors {
            let from = room(&world, door.from);
            world.room_mut(from).unwrap().exits[door.way] = Some(Exit {
                description: "".into(),
                keyword: door.names.into(),
                flags: door.flags,
                key: door.key,
                to: door.to,
            });
        }
        if let Some(room) = scene.without {
            let _ = world.remove_room(world.find_room(room).unwrap()).unwrap();
            assert_eq!(world.highest_room(), GATES.last().copied());
        }
        let pattern = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let (pattern, _) = world.extract_character(pattern, Things::Go).unwrap();
        let pattern = pattern.with(Money::default());
        let mut ids: Vec<CharacterId> = Vec::new();
        let mut all_bonds = Vec::new();
        for person in &scene.people {
            let (flags, bonds) = Unbound::split(Flags {
                affected: person.affected,
                more: person.more,
                immunity: person.immunity,
            });
            let mut newcomer = pattern.clone();
            let name = person.file.map_or_else(
                || format!("person{}", ids.len()),
                |file| file.name.to_owned(),
            );
            newcomer.about.short_description = name.as_str().into();
            // The synthetic body has no description until its first round.
            if matches!(person.body, Body::OfKind(MonsterNumber(21141))) {
                newcomer.about.long_description = None;
            }
            // A monster gets its permanent flags from its record. This scene supplies
            // only loose flags below. Only the player's own body gets racial gifts.
            let own = if person.is_monster() {
                OwnFlags::OfRecord(Flags::default())
            } else {
                OwnFlags::OfRace
            };
            newcomer.causes = Causes::new(person.numbers(), own, Effects::default());
            let position = person.position.into();
            // Nobody comes dying: they are wounded here.
            let whole = person.hit_points.max(1);
            newcomer.life = Life::new(whole, position, person.experience, person.classes.levels);
            newcomer.conditions = person.conditions;
            newcomer.energy = Energy::new(person.mana, person.moves);
            newcomer.traits.race = person.race;
            newcomer.traits.alignment = person.alignment;
            let player = |world: &mut World, name: &str, newcomer| {
                let mut player = Player::default();
                player.learned.classes = person.classes.set.0;
                player.rank.trust = person.trust();
                if matches!(fights, FightDriver::Combat { reader } if reader == ids.len()) {
                    player.rank.god.commands = 1 << game::commands::Group::General as u32;
                    player.rank.log = game::channels::log::Wanted::from_bits(1); // LOG_MPROG
                }
                player.home = Home::new(person.home, 0);
                player.settings.flags = person.chosen;
                let mut skills = Vec::new();
                for (spell, percent) in &person.knows {
                    let place = usize::from(spell.number());
                    skills.resize(skills.len().max(place + 1), Learned::default());
                    skills[place].learned = *percent;
                }
                player.learned.skills = skills.into_iter().collect();
                player.learned.death = person.last_death.map(Took::death);
                world.enter_player(login(name), newcomer, player)
            };
            // The C++ driver takes the numbers from the scene. The Rust game makes the
            // monster from its template. Catch stale overrides before comparing the skill.
            let of_kind = |world: &mut World, kind| {
                let id = world.new_monster(kind, NOW, &mut Lowest).unwrap();
                let numbers = world.numbers_of(id).unwrap();
                assert_eq!(person.abilities, abilities(&numbers), "{kind:?}");
                assert_eq!(person.constitution, numbers.constitution, "{kind:?}");
                id
            };
            let id = match person.body {
                Body::Monster => {
                    let nature = person.nature.with(MonsterFlags::ISNPC);
                    newcomer.traits.flags = match person.is_god {
                        true => nature.with(MonsterFlags::IMMORTAL),
                        false => nature,
                    };
                    let monster = Monster::new(MONSTER, name.as_str().into(), NOW);
                    world.enter_monster(monster, newcomer).unwrap()
                }
                Body::Player => player(&mut world, &name, newcomer),
                Body::ShapeOf(kind) => {
                    let about = newcomer.about.clone();
                    let behind = format!("behind{}", ids.len());
                    let own = player(&mut world, &behind, newcomer);
                    world.about_mut(own).unwrap().short_description = behind.as_str().into();
                    let id = of_kind(&mut world, kind);
                    *world.about_mut(id).unwrap() = about;
                    in_shape(&mut world, own, id);
                    let all = format!("beast {name} {behind}");
                    assert!(world.name_monster(id, all.as_str().into()));
                    let _ = world.take_position(id, person.position);
                    id
                }
                Body::OfKind(kind) => {
                    let id = of_kind(&mut world, kind);
                    *world.about_mut(id).unwrap() = newcomer.about;
                    if !named_in_file(kind) {
                        assert!(world.name_monster(id, name.as_str().into()));
                    }
                    let made = *world.character(id).unwrap().energy();
                    world.pay_mana(id, i32::from(made.mana()) - i32::from(person.mana));
                    world.pay_movement(id, i32::from(made.movement()) - i32::from(person.moves));
                    let _ = world.take_position(id, person.position);
                    id
                }
            };
            assert!(world.choose(id, PlayerFlags::ECHO, true));
            assert!(world.choose(id, PlayerFlags::COLOR, person.sees_colors));
            if person.is_monster() {
                for class in Class::ALL {
                    if person.classes.set.has(class) {
                        let level = person.classes.levels.of(class);
                        assert_eq!(level, person.level(), "a monster has one level");
                        world.takes_up(id, class, |_| None);
                    }
                }
                if !person.is_untaught() {
                    for (spell, percent) in &person.knows {
                        world.teach(id, *spell, Known(*percent));
                    }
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
            // Only a template may have supplied a different alignment. Even a
            // shift by zero would limit the alignment already given to a player.
            if was != person.alignment {
                world.leans(id, person.alignment.saturating_sub(was));
            }
            assert_eq!(
                world.character(id).unwrap().traits().alignment,
                person.alignment
            );
            for (of, hours, change) in &person.under {
                let effect = Effect {
                    of: of.number().try_into().unwrap(),
                    left: (*hours).into(),
                    change: *change,
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                };
                world
                    .effects_mut(id)
                    .unwrap()
                    .begin_raw_for_conformance(effect);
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
            ids.push(id);
            all_bonds.push(bonds);
        }
        for ((id, person), bonds) in ids.iter().zip(&scene.people).zip(all_bonds) {
            // An effect goes along into another body, and a flag of their own does not.
            assert!(
                person.is_monster() || !bonds.has(AffectFlags::CHARM),
                "no flag of their own charms a player: see `Person::under`"
            );
            if let Some(leader) = person.follows {
                world.follow(*id, ids[leader]).unwrap();
            }
            // Whoever changes their body leaves this flag behind, but takes the effect along that
            // `bind` has for it. So it is only for those who can be in no group here.
            let leader = world.leader(*id).unwrap_or(*id);
            let group = AffectFlags::GROUP;
            let is_in = bonds.has(group) && world.take_in(leader, *id).is_ok();
            let bonds = if is_in { bonds.without(group) } else { bonds };
            bind(&mut world, *id, bonds);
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
                seat(&mut world, *who, ids[mount]);
            }
            if let Some(whom) = person.fights {
                let _ = world.start_fight(*who, ids[whom]);
            }
            if let Some(whom) = person.hates {
                assert!(world.begins_to_feel(game::world::live::Feeling::Hate, *who, ids[whom]));
            }
            if let Some(whom) = person.hunts {
                let range = Range {
                    ways: Ways {
                        closed_doors: true,
                        other_zones: false,
                    },
                    rooms: 1000,
                };
                world.begins_to_hunt(*who, Quarry::Somebody(ids[whom]), range, 0);
            }
            if person.is_ready {
                world.waits_for_others(*who, Skill::GroupAttack, 0);
            }
            if let Some(position) = person.falls {
                let _ = world.take_position(*who, position);
            }
        }
        for (who, person) in ids.iter().zip(&scene.people) {
            assert!(!person.holds || world.hold(*who), "{who:?} cannot");
            world.gains_blows(*who, person.blows);
        }
        let mut things = Vec::new();
        for thing in &scene.things {
            let place = match thing.at {
                At::Worn(who, slot) => ItemPlace::Worn(ids[who], slot),
                At::Carried(who) => ItemPlace::Carried(ids[who]),
                At::OnTheFloor(place) => ItemPlace::Room(room(&world, place)),
                At::Inside(what) => ItemPlace::Inside(things[what]),
            };
            // Use this world's entry, since the smaller tables have
            // different positions. The C++ driver creates things before
            // hiding any kinds, so even a missing kind can supply one.
            let kind = world
                .item_kinds()
                .find(thing.number)
                .or_else(|| Kinds::All.known().items.find(thing.number));
            let mut item = match kind {
                Some(kind) => making::exact_item(kind, &mut Lowest),
                None => blank(thing.number),
            };
            if kind.is_none() {
                item.name = "something".into();
                item.short_description = "something".into();
            }
            item.flags = thing.flags;
            item.values = thing.values;
            item.effects = thing.effects;
            item.remains = thing.died.map(|died| {
                let name = |who: CharacterId| world.character(who).unwrap().login().unwrap().name();
                let (name, kind) = match died {
                    Dead::Monster(kind) => (None, Some(kind)),
                    Dead::Player(who) => (Some(name(world.who_is(ids[who])).as_bytes()), None),
                    Dead::Away(_) => (Some(&b"away"[..]), None),
                };
                Remains {
                    name: name.map(Text::from),
                    kind,
                    level: 0,
                }
            });
            if let Some(left) = thing.left {
                item.name = format!("{} {}", left.what, left.name).as_str().into();
                let called = format!("the {} of {}", left.what, left.name);
                item.short_description = called.as_str().into();
                item.weight = left.weight.into();
                item.remains = Some(Remains {
                    name: Some(left.name.into()),
                    kind: match thing.died {
                        Some(Dead::Monster(kind)) => Some(kind),
                        Some(Dead::Player(_) | Dead::Away(_)) | None => None,
                    },
                    level: left.level,
                });
            }
            item.has_hours(thing.hours);
            let id = world.add_item(item, place).unwrap();
            if let Some(how) = thing.rots {
                assert!(decay::begin(id, how, thing.hours, &mut world));
            }
            things.push(id);
        }
        Ours {
            scene,
            fights,
            now: NOW,
            owns: ids.iter().map(|id| world.who_is(*id)).collect(),
            world,
            ids,
            typing: 0,
            whose: Whose::HANDED_ON,
            things,
            corpses: Vec::new(),
            read: vec![String::new(); scene.people.len()],
            flees: scene.people.iter().map(|person| person.flees).collect(),
            shields: scene.people.iter().map(|person| person.shield).collect(),
            random: Seeded::new(seed),
            events: Vec::new(),
            waits: Waits::default(),
            sky: SKIES[usize::from(scene.sky)],
            hour: 0,
            can_all: true,
            suggests: false,
        }
    }

    /// Whose save there is besides those who play.
    fn away(&self) -> Option<Away> {
        self.scene
            .things
            .iter()
            .find_map(|thing| match thing.died? {
                Dead::Away(save) => save,
                Dead::Monster(_) | Dead::Player(_) => None,
            })
    }

    fn place(&self, who: CharacterId) -> usize {
        let body = self.world.body_of(who);
        let of = |all: &[CharacterId], id| all.iter().position(|one| *one == id);
        let of_those_there = of(&self.ids, body).or_else(|| of(&self.owns, body));
        // The caster may be in a body that is new.
        let is_behind = || of(&self.owns, self.world.who_is(body));
        of_those_there.or_else(is_behind).unwrap()
    }

    /// Whether they were not there before the spell.
    fn is_called(&self, who: CharacterId) -> bool {
        !self.ids.contains(&who) && !self.owns.contains(&who)
    }

    fn number(&self, who: CharacterId) -> i64 {
        self.place(who).try_into().unwrap()
    }

    fn person(&self, who: CharacterId) -> &Person {
        &self.scene.people[self.place(who)]
    }

    /// Somebody is struck, and runs if they do that.
    fn runs(&mut self, who: CharacterId) {
        let place = self.place(who);
        if std::mem::take(&mut self.flees[place]) {
            let near = self.world.find_room(Place::Near.room()).unwrap();
            let _ = self.world.enter(who, near).unwrap();
        }
    }

    fn bury(&mut self, death: Death) {
        self.bury_settled(death.unrewarded());
    }

    fn bury_settled(&mut self, death: Settled) {
        let corpse = blank(ItemNumber::NONE);
        let buried = self.world.bury(death, corpse, &mut Lowest);
        // The server makes no corpse here, and so no pile of their gold.
        if let Some(corpse) = buried.expect("they die once").corpse {
            let mut new = self.world.with_all_inside(corpse);
            new.retain(|item| !self.things.contains(item));
            self.corpses.extend(new);
        }
    }

    /// Something happens, after all that was read until now.
    fn reads(&mut self, line: &str) {
        self.reads_as(0, line);
    }

    fn reads_as(&mut self, who: usize, line: &str) {
        self.typing = who;
        let me = self.ids[who];
        let is = self.world.character(me).unwrap();
        let flags = self.world.flags_of(me).unwrap().affected;
        let actor = Actor {
            hidden: flags.has(AffectFlags::HIDE) && !is_a_chameleon(&self.world, me),
            paralysed: flags.has(AffectFlags::PARALYSIS),
            ..typed::somebody(
                is.life().position().known().unwrap(),
                is.life().level(),
                self.scene.people[who].is_god.into(),
            )
        };
        types(self, actor, me, line, Ours::come_out, |ours, call| {
            ours.whose = call.whose();
            let argument = call.argument();
            match call.command().handler() {
                Handler::Track => game::hunt::kneel(ours, me, argument),
                Handler::Compare => wearing::compare(ours, me, argument),
                Handler::Wear => wearing::wear(ours, me, argument),
                Handler::Wield => wearing::wield(ours, me, argument),
                Handler::Grab => wearing::grab(ours, me, argument),
                Handler::QuickDraw => wearing::quick_draw(ours, me, argument),
                Handler::Remove => wearing::remove(ours, me, argument),
                Handler::Mount => riding::rides(ours, me, call.command().number(), argument),
                Handler::Load => wearing::notch(ours, me, argument),
                Handler::Suggestion => {
                    ours.suggests = true;
                    suggest(ours, call);
                    ours.suggests = false;
                }
                _ if use_magic(ours, &call) => {}
                _ => use_skill(ours, call).unwrap_or_else(|missing| panic!("{missing:?}")),
            }
        });
        self.comes_home(who);
        self.typing = 0;
    }

    /// Time for ongoing spells, including their ordinary upkeep.
    fn pulse(&mut self, heart: &mut Heart<Timer>) {
        heart.begin(self.now);
        while let Some(due) = heart.next(&mut self.world) {
            match due {
                Due::Timer {
                    what: Timer::Rite(rite),
                    ..
                } => {
                    if let Some(beat) = together::goes_on(self, rite) {
                        beat.goes_on(self);
                    }
                }
                Due::Timer {
                    what: Timer::Effect(one),
                    ..
                } => {
                    // The scene puts a flag on a synthetic bond, with no C++ timer.
                    if self
                        .world
                        .character(one.who())
                        .and_then(|who| who.causes().effects().get(one.effect()))
                        .is_some_and(|effect| effect.of != NO_SKILL)
                    {
                        due::goes_off(self, one);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whoever has left their shape is in their own body.
    fn comes_home(&mut self, who: usize) {
        let own = self.owns[who];
        if self.world.character(self.ids[who]).is_none() && self.world.room_of(own).is_some() {
            self.ids[who] = own;
        }
    }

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

    /// They lose all that they have, and die of it.
    fn falls(&mut self, who: CharacterId) -> Fate {
        let whole = self.world.character(who).unwrap().life().hit_points();
        self.wounds(who, whole + 11)
    }

    /// What befalls whoever has hurt or struck somebody who still lives.
    fn befalls(&mut self, by: CharacterId, who: CharacterId) {
        let place = self.place(who);
        match std::mem::replace(&mut self.shields[place], Shield::None) {
            Shield::None => {}
            Shield::Rocks => self.world.holds_back(by, 24),
            Shield::Kills => assert_eq!(self.falls(by), Fate::Died),
        }
        self.runs(who);
    }

    /// Who was not there before, from the oldest on, as the driver counts them.
    fn comers(&self) -> Vec<CharacterId> {
        let comers = (self.world.characters())
            .filter(|(id, _)| self.is_called(*id))
            // A god who was in a monster that is dead is nowhere, as before.
            .filter(|(id, is)| !is.is_player() || self.world.room_of(*id).is_some());
        let mut comers: Vec<_> = comers.map(|(id, _)| id).collect();
        comers.reverse();
        comers
    }

    /// What has happened since the last time, and how it all is now.
    fn seen(&mut self) -> Seen {
        self.happens(None);
        self.waits.take(&mut self.world);
        let comers = self.comers();
        let all: Vec<_> = self.ids.iter().chain(&comers).copied().collect();
        let find = |who: CharacterId| all.iter().position(|id| *id == who);
        let acts = |who: CharacterId| {
            let place = find(self.world.body_of(who));
            place.unwrap_or_else(|| self.place(who)) as i64
        };
        // An own body that waits is still there.
        let whose = |who: CharacterId| find(who).map_or_else(|| acts(who), |place| place as i64);
        let after = |id: &CharacterId| {
            let Some(character) = self.world.character(*id) else {
                return DEAD;
            };
            // A monster waits by itself, also if a player stands in for it.
            let is_somebody = self.ids.contains(id) || character.is_shape();
            let is_connected = !is_somebody || {
                let person = self.person(*id);
                person.is_monster() || !person.is_away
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
                        effect.caster.map_or(-1, acts),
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
                waits: self.waits.of(&self.world, *id, is_connected),
                moves: character.energy().movement().into(),
                hit_points: character.life().hit_points().into(),
                experience: character.life().experience(),
                alignment: character.traits().alignment.into(),
                conditions: [Condition::Drunk, Condition::Full, Condition::Quenched]
                    .map(|which| character.conditions().of(which).into()),
                mount: self.world.mount(*id).map_or(-1, whose),
                leader: self.world.leader(*id).map_or(-1, whose),
                nature: MonsterFlags(character.traits().flags.0 & TAMED.0),
                roams: character.kind() != Kind::Player
                    && character.traits().flags.has(MonsterFlags::ROAM),
                gold: self.world.gold_in(Purse::Hand(*id)).unwrap(),
                constitution: self.world.numbers_of(*id).unwrap().constitution.into(),
                effects: effects.collect(),
            }
        };
        assert_eq!(self.world.check(), Vec::<String>::new());
        let thing = |(id, item): (ItemId, &Item)| ThingAfter {
            at: match self.world.place(id) {
                Some(ItemPlace::Carried(who)) => [-1, whose(who)],
                Some(ItemPlace::Worn(who, slot)) => [slot.number() as i64, whose(who)],
                Some(ItemPlace::Room(room)) => [-2, self.world.room(room).unwrap().number().0],
                Some(ItemPlace::Inside(other)) => {
                    let place = self.things.iter().position(|id| *id == other);
                    // An unnumbered container can have come into the world
                    // in this turn. Only burial itself is outside this scene.
                    match place {
                        Some(place) => [-3, place as i64],
                        None if self.corpses.contains(&other) => LOST,
                        None => [-3, -1],
                    }
                }
                Some(ItemPlace::Lot(_)) | None => LOST,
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
            hours: item.hours().into(),
            rots: item.perishes().map_or(-1, |how| how as i64),
            level: item.level,
            weight: self.world.weight(id).into(),
            wear: item.wear.0.into(),
            cost: item.cost.into(),
            rent: item.rent.number().into(),
            durability: item.durability,
            bulk: item.encumbrance,
            no_loot: item.no_loot.into(),
            effects: (item.effects.iter())
                .map(|effect| [effect.on.into(), effect.by])
                .collect(),
            texts: texts_of(item),
        };
        let known = self.ids.iter().filter_map(|id| {
            self.world.character(*id)?.player()?;
            // With what they wear and are under for it.
            let skills = self.world.skills_of(*id)?;
            let known = Skill::ALL
                .iter()
                .map(move |&which| (which, skills.percent(which)));
            let known = known.filter(|(_, percent)| *percent > 0);
            Some(known.map(|(skill, percent)| [whose(*id), skill.number().into(), percent.into()]))
        });
        let known = known.flatten().collect();
        let players = self.ids.iter().filter_map(|id| {
            let is = self.world.character(*id)?;
            let mut all = vec![whose(*id)];
            let death = &is.player()?.learned.death;
            all.extend(is.life().levels().0.map(i64::from));
            all.extend(death.as_ref().map_or([-1, 0, 0], |death| {
                [
                    death.class.into(),
                    death.level.into(),
                    death.experience.into(),
                ]
            }));
            all.push(self.world.has_chosen(*id, PlayerFlags::THIEF).into());
            Some(all)
        });
        let players = players.collect();
        let items: Vec<_> = self.world.items().collect();
        let items = items.into_iter().rev();
        let doors = [Place::Here, Place::Near, Place::Far].map(Place::room);
        let doors = doors.into_iter().flat_map(|number| {
            let room = self
                .world
                .find_room(number)
                .and_then(|id| self.world.room(id));
            let exits = &room.unwrap().exits;
            Direction::ALL.into_iter().filter_map(move |way| {
                let flags = exits[way].as_ref()?.flags.0;
                Some([number.0, way.number().into(), flags.into()])
            })
        });
        let takes_part = |spell: &Skill| self.world.takes_part(self.ids[0], *spell).is_some();
        let rites = [Skill::Enforest, Skill::Inferno].into_iter();
        let rites = rites.filter(takes_part).map(|spell| spell.number().into());
        let auras =
            { Aura::ALL.into_iter() }.filter(|aura| self.world.has_aura(self.ids[0], *aura));
        let rites = rites.chain(auras.map(|aura| aura.number().into()));
        let pulses = self.world.pulses_of(self.ids[0]);
        let pulses = std::iter::repeat_n(i64::from(Skill::Pulse.number()), pulses);
        let mut rites: Vec<_> = rites.chain(pulses).collect();
        let mut charges = Vec::new();
        for &who in &self.ids {
            for (spell, on) in self.world.energy_of(who) {
                charges.push((self.number(who), i64::from(spell.number()), self.number(on)));
            }
        }
        let monk = self.world.absorption(self.ids[0]);
        if monk.is_some() {
            rites.push(Skill::ChargeElements.number().into());
        }
        let absorbing = monk.map(|m| (m.on(), i64::from(m.unpaid())));
        let held = monk
            .into_iter()
            .flat_map(|m| m.spells())
            .map(|(spell, direct)| (spell.number().into(), direct))
            .collect();
        rites.sort_unstable();
        let pairs = |whom: &dyn Fn(CharacterId) -> Option<CharacterId>| {
            let who = self.ids.iter().enumerate();
            who.filter_map(|(who, id)| Some((who as i64, self.number(whom(*id)?))))
                .collect()
        };
        let fights = pairs(&|who| self.world.opponent(who));
        let holds = pairs(&|who| self.world.captive(who));
        let probes = pairs(&|who| self.world.probes(who));
        let ready = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(who, id)| {
                self.world.room_of(*id)?;
                self.world.takes_part(*id, Skill::GroupAttack).map(|_| who)
            })
            .collect();
        let blows = self.ids.iter().enumerate();
        let blows = blows.map(|(who, id)| (who as i64, self.world.more_blows(*id).into()));
        let blows = blows.filter(|(_, more)| *more != 0).collect();
        Seen {
            doors: doors.collect(),
            sky: SKIES.iter().position(|sky| *sky == self.sky).unwrap() as i64,
            things: (items.filter(|(id, _)| !self.corpses.contains(id)))
                .map(thing)
                .collect(),
            people: all.iter().map(after).collect(),
            built: comers
                .iter()
                .map(|id| built(&self.world, *id, self.now))
                .collect(),
            events: std::mem::take(&mut self.events),
            charges,
            absorbing,
            held,
            rites,
            ready,
            probes,
            players,
            known,
            drawn: std::mem::take(&mut self.random.drawn),
            fights,
            holds,
            blows,
        }
    }
}

fn texts_of(item: &Item) -> Vec<String> {
    let empty = Text::default();
    let own = [
        &item.name,
        &item.short_description,
        item.description.as_ref().unwrap_or(&empty),
        &item.action_description,
    ];
    let more = item.extras.iter();
    let more = more.flat_map(|extra| [&extra.keywords, &extra.description]);
    let read = |text: &Text| String::from_utf8(text.as_bytes().to_vec()).unwrap();
    own.into_iter().chain(more).map(read).collect()
}

fn built(world: &World, id: CharacterId, now: UnixTime) -> Built {
    let is = world.character(id).unwrap();
    let numbers = world.numbers_of(id).unwrap();
    let Kind::Monster(kind) = is.kind() else {
        panic!("somebody new plays");
    };
    Built {
        kind: kind.0.into(),
        level: is.life().level().into(),
        most_hit_points: numbers.most_hit_points.into(),
        race: is.traits().race.into(),
        sex: numbers.sex.into(),
        to_hit: numbers.hit_bonus.into(),
        to_damage: numbers.damage_bonus.into(),
        dice: numbers.dice.into(),
        sides: numbers.sides.into(),
        blows: is.traits().attacks.into(),
        armor: numbers.armor.into(),
        abilities: counted(&world.abilities_of(id).unwrap())
            .map(i64::from)
            .to_vec(),
        most_mana: numbers.more_mana.into(),
        most_moves: numbers.more_movement.into(),
        years: (now.0 - numbers.born) / SECONDS_IN_A_YEAR,
        classes: world.classes_of(id).unwrap().set.0.into(),
        names: String::from_utf8_lossy(world.name_of(id).unwrap()).into(),
        looks: String::from_utf8_lossy(is.about().long_description()).into(),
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
        // Nobody is behind whom a spell has called, or in a shape any more once its player has
        // gone back, or in an own body that waits.
        let is_left = |is: &Character| is.is_shape() || self.is_called(who);
        let is_left = self.world.character(who).is_some_and(is_left);
        let is_left = is_left && self.world.who_is(who) == who;
        let is_empty = is_left || self.world.body_of(who) != who;
        if is_empty || self.person(who).is_away {
            Attention::Away
        } else if self.person(who).writes {
            Attention::Writes
        } else {
            Attention::Reads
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

    fn keep(&mut self, line: LogLine<'_>) {
        let text = String::from_utf8(line.text().to_vec()).unwrap();
        self.happens(Some(Event::Logged(text)));
    }
}

/// Nothing betrays them while they hide: the skin of a chameleon.
fn is_a_chameleon(world: &World, who: CharacterId) -> bool {
    let effects = world.character(who).unwrap().causes().effects();
    effects.any_of(Skill::ChameleonSkin.number() as i16)
}

impl Pages for Ours<'_> {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        if self.attention(who) == Attention::Away {
            return;
        }
        if self.world.has_chosen(who, PlayerFlags::CONTINUOUS) {
            return self.tell(who, Line::Colored(text));
        }
        let reader = Reader {
            colors: self.world.sees_colors(who),
            pages: true,
            compact: false,
        };
        let (page, _) = Pager::show(text.into(), reader);
        self.send(who, &page);
    }
}

/// No programs in these zones. The stories let a real one answer.
impl game::hunt::Tracking for Ours<'_> {
    fn keeps_from_hunters(&mut self, _: CharacterId) -> bool {
        false
    }
}

impl Played for Ours<'_> {
    fn looks_into(&mut self, room: RoomId) {
        self.happens(Some(Event::Scries {
            who: self.number(self.player()),
            room: self.world.room(room).unwrap().number().0,
        }));
    }

    fn pushed(&mut self, who: CharacterId, way: Direction) {
        self.happens(Some(Event::Pushed {
            who: self.number(who),
            way: way.number().into(),
        }));
    }

    fn player(&self) -> CharacterId {
        self.ids[self.typing]
    }

    fn whose(&self) -> Whose {
        self.whose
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

// Only getting something off the floor and putting it away. The
// command that shows a room elsewhere, donate, is never asked for.
impl game::looking::Eyes for Ours<'_> {
    fn follow_trail(&mut self, _: CharacterId) {
        unreachable!("neither command looks for a trail");
    }
}
impl game::calendar::Daytime for Ours<'_> {
    fn hour(&self) -> u8 {
        self.hour
    }
}

impl game::giving::Scene for Ours<'_> {
    fn has_got(&mut self, _: CharacterId, _: CharacterId, _: game::giving::Gift) {
        // No programs on the receiver in these scenes.
    }
}

impl game::carrying::Scene for Ours<'_> {}

impl Handling for Ours<'_> {
    fn springs(&mut self, _: CharacterId, item: ItemId) -> bool {
        let thing = self.world.item(item).unwrap();
        assert!(
            thing.kind.known() != Some(ItemKind::Trap) || thing.values[3] <= 0,
            "an armed trap"
        );
        false
    }

    fn handled(&mut self, by: CharacterId, item: ItemId, how: Handled) {
        if self.world.item(item).is_none() || self.world.character(by).is_none() {
            return;
        }
        let which = self
            .things
            .iter()
            .position(|one| *one == item)
            .unwrap_or_else(|| {
                // Only the beast drops a thing made in an earlier turn.
                assert_eq!(how, Handled::Dropped);
                self.things.push(item);
                self.things.len() - 1
            });
        self.happens(Some(Event::Handled {
            thing: which as i64,
            who: self.number(by),
            how,
        }));
        match self.scene.things.get(which).and_then(|thing| thing.program) {
            Some(Does::Vanish) => {
                self.world.remove_item(item).unwrap();
            }
            Some(Does::DropAll) => {
                let floor = ItemPlace::Room(self.world.room_of(by).unwrap());
                let carried: Vec<_> = self.world.items_in(ItemPlace::Carried(by)).collect();
                for item in carried {
                    self.world.put(item, floor).unwrap();
                }
            }
            None => {}
        }
    }
}

impl Making for Ours<'_> {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.world, &mut self.random)
    }
}

impl Breaks for Ours<'_> {
    fn breaks(&mut self, who: CharacterId, item: ItemId) {
        scraps::breaks(self, who, item, Harm::Blow);
    }
}

impl game::fight::FeelsAura for Ours<'_> {
    fn feels_aura(&mut self, by: CharacterId, who: CharacterId, points: i32, aura: Aura) -> bool {
        self.happens(Some(Event::Aura {
            by: self.number(by),
            who: self.number(who),
            points: points.into(),
            with: aura.number().into(),
        }));
        // As in note_aura, combat itself is outside this comparison.
        let immunity = self.world.flags_of(who).unwrap_or_default().immunity;
        let here = self
            .world
            .room_of(who)
            .and_then(|room| self.world.room(room));
        let wet = here.is_some_and(|room| room.sector == Sector::Underwater.into());
        let harm = rules::blows::Harm::of(aura.number());
        rules::blows::arrives(points, harm, wet, &immunity) > 0
    }
}

impl Strikes for Ours<'_> {
    fn strikes(&mut self, by: CharacterId, who: CharacterId, blow: Blow) -> Result<Here, Gone> {
        let with = match blow {
            Blow::Plain => -1,
            Blow::Backstab => Skill::Backstab.number().into(),
            Blow::OffHand | Blow::Missile => unreachable!("no skill does {blow:?}"),
        };
        self.world.still_there(by)?;
        if self.world.character(who).is_some() {
            self.happens(Some(Event::Struck {
                by: self.number(by),
                who: self.number(who),
                with,
            }));
            match self.person(who).frail {
                true => assert_eq!(self.falls(who), Fate::Died),
                false => self.befalls(by, who),
            }
        }
        self.world.still_there(by)
    }

    fn reaches(&mut self, by: CharacterId, who: CharacterId, missile: Missile) {
        let thing = self.things.iter().position(|one| *one == missile.item);
        self.waits.take(&mut self.world);
        let waits = self.waits.of(&self.world, by, !self.person(by).is_away);
        self.happens(Some(Event::Reaches {
            by: self.number(by),
            who: self.number(who),
            thing: thing.unwrap().try_into().unwrap(),
            way: missile.way as i64,
            rooms: missile.rooms.into(),
            waits,
        }));
        let there = self.world.room_of(who).unwrap();
        self.world
            .put(missile.item, ItemPlace::Room(there))
            .unwrap();
    }
}

impl Flees for Ours<'_> {
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.happens(Some(Event::Flees {
            who: self.number(who),
        }));
        self.runs(who);
        self.world.still_there(who)
    }
}

impl Clock for Ours<'_> {
    fn now(&self) -> UnixTime {
        self.now
    }
}

/// Only named players have files here, in memory. A handover saves the recipient first.
impl Saving for Ours<'_> {
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        if let Some(away) = self.away() {
            let is = &save.save().character;
            let class = is.death.as_ref().map_or(-1, |death| death.class.into());
            self.happens(Some(Event::Kept {
                level: is.levels.now.into_iter().max().unwrap().into(),
                experience: is.points.experience.into(),
                class,
            }));
            return Err(match away.is_refused {
                true => InFile::Last,
                false => InFile::This,
            });
        }
        let who = whose(&self.world, &save);
        self.happens(Some(Event::Saved {
            who: self.number(who),
        }));
        if let Some(file) = self.person(who).file {
            let mut files = crate::disk::Files {
                is_full: file.full,
                ..Default::default()
            };
            return files.save(&mut self.world, save);
        }
        Err(InFile::Last)
    }
}

impl Sweeps for Ours<'_> {
    /// No zone sleeps here.
    fn wake(&mut self, _: ZoneNumber) {}
}

impl game::hunt::Walks for Ours<'_> {
    fn walks(&mut self, who: CharacterId, way: Direction) {
        self.happens(Some(Event::Walks {
            who: self.number(who),
            way: way.number() as i64,
        }));
    }
}

impl Arrives for Ours<'_> {
    fn look(&mut self, who: CharacterId) {
        self.happens(Some(Event::Looks {
            who: self.number(who),
        }));
    }

    fn die(&mut self, who: CharacterId) {
        self.happens(Some(Event::Trapped {
            who: self.number(who),
        }));
    }
}

impl game::speech::Speaking for Ours<'_> {
    fn overhear(&mut self, _: CharacterId, _: &[u8]) {
        // No programs listening in these rooms. The telling driver compares them.
    }
    fn write_on(&mut self, _: CharacterId, _: ItemId) {
        unreachable!("no monster writes")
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
    fn idles(&mut self, _: CharacterId) {
        unreachable!("no hour passes");
    }
}

impl game::socials::Acting for Ours<'_> {
    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]) {
        game::socials::act_out(self, crate::deeds::shipped(), who, command, argument);
    }
}

impl game::fight::WithoutKiller for Ours<'_> {
    fn dies(&mut self, death: Settled) {
        self.happens(None);
        assert!(!death.is_for_the_morgue());
        self.bury_settled(death);
    }
}

// Only what the procedure itself did. The whole wound is compared in blows.
impl game::fight::Cursed for Ours<'_> {
    fn after_the_eye(&mut self, _: CharacterId, _: CharacterId, death: Option<Death>) {
        self.happens(None);
        if let Some(death) = death {
            self.bury(death);
        }
    }
}

impl procedures::Scene for Ours<'_> {}
impl procedures::Driver for Ours<'_> {}

impl abilities::Scene for Ours<'_> {
    fn most(&self, who: CharacterId) -> game::fight::Most {
        recovery::most(self, who)
    }

    fn sets_off(&mut self, who: CharacterId, what: Skill, on: CharacterId) {
        assert_eq!(who, self.player());
        self.can_all &= goes_off(self, what, on).is_ok();
    }
}

impl Obeying for Ours<'_> {
    fn does(&mut self, who: CharacterId, line: &[u8], whose: Whose) {
        if !self.suggests {
            return following::does(self, who, line, whose);
        }
        assert_eq!(whose, Whose::HANDED_ON);
        let (who, line) = (self.number(who), String::from_utf8(line.to_vec()).unwrap());
        self.happens(Some(Event::Obeys { who, line }));
    }
}

/// A guard order, a charmed monster, the cook or a magician using a ball.
impl following::Commands for Ours<'_> {
    fn carries_out(&mut self, who: CharacterId, call: &Call) -> bool {
        let handler = call.command().handler();
        let argument = call.argument();
        if handler == Handler::Use {
            assert_eq!(self.player(), who);
            self.whose = call.whose();
            return use_magic(self, call);
        }
        match handler {
            Handler::Guard => guard::guard(self, who, argument),
            Handler::Put => game::carrying::put(self, who, argument),
            Handler::Remove => wearing::remove(self, who, argument),
            // do_kill delegates to do_hit on monsters. A god's own
            // command, with the power to kill outright, does not get here.
            Handler::Kill if self.world.character(who).is_some_and(|is| !is.is_player()) => {
                game::attacking::hit(self, who, argument);
            }
            _ => return false,
        }
        true
    }
}

impl game::actions::FileLog for Ours<'_> {
    fn file_log(&mut self, _: game::actions::Action<'_>) {}
}

impl Magic for Ours<'_> {
    fn last_save(&mut self, name: &Name) -> Option<Writable> {
        self.away().map(|away| away.save(name))
    }

    fn sky(&self) -> Sky {
        self.sky
    }

    fn set_sky(&mut self, sky: Sky) {
        self.sky = sky;
    }

    fn is_warm(&self) -> bool {
        !self.scene.snows
    }

    fn is_night(&self) -> bool {
        self.scene.sun == 0
    }

    fn attacks(&mut self, who: CharacterId, whom: CharacterId) {
        if let FightDriver::Combat { .. } = self.fights {
            return game::fight::begin(self, who, whom);
        }
        // Whether it comes to it is for the fight: nobody fights two, themselves, or while they die.
        let _ = self.world.start_fight(who, whom);
        self.happens(Some(Event::Attacked {
            who: self.number(who),
            whom: self.number(whom),
        }));
    }

    fn strikes_back(&mut self, who: CharacterId, whom: CharacterId) {
        self.happens(Some(Event::StruckBack {
            who: self.number(who),
            whom: self.number(whom),
        }));
        let position = self.world.character(who).unwrap().life().position();
        let is_able = position.number() > Coded::from(Position::Stunned).number();
        if is_able && self.world.attacker_count(whom) < 6 {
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
            mana: self
                .world
                .character(by)
                .expect("still there")
                .energy()
                .mana()
                .into(),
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
        self.befalls(by, who);
        Fate::Lives
    }

    fn hurts_oneself(&mut self, who: CharacterId, points: i32, with: Means) {
        self.happens(Some(Event::Hurt {
            by: self.number(who),
            who: self.number(who),
            points: points.into(),
            with: with.number().into(),
            mana: self
                .world
                .character(who)
                .expect("still there")
                .energy()
                .mana()
                .into(),
        }));
        if let Some(death) = self.world.hurt(who, points) {
            self.bury(death);
        }
    }

    fn shows(&mut self, by: CharacterId, who: CharacterId, points: i32, skill: Skill) {
        self.happens(Some(Event::Shown {
            by: self.number(by),
            who: self.number(who),
            points: points.into(),
            with: skill.number().into(),
        }));
        self.runs(who);
    }

    fn says(&mut self, _: CharacterId, words: &'static str) {
        self.happens(Some(Event::Says(words.to_owned())));
    }

    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Means) {
        self.happens(Some(Event::Noticed {
            who: self.number(monster),
            caster: self.number(caster),
            spell: spell.number().into(),
        }));
    }
}

/// Everything that can make somebody more or less immune against this.
pub fn against(kind: Immunities, which: u8) -> Immunity {
    let if_so = |is: bool| if is { kind } else { Immunities(0) };
    Immunity {
        resistant: if_so(which & 1 != 0),
        immune: if_so(which & 2 != 0),
        susceptible: if_so(which & 4 != 0),
    }
}
