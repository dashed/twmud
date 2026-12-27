//! The commands of gods: whom they may touch ([`whom`]), where somebody is ([`places`]), how
//! others see them ([`seen`]), their connections ([`links`]), acting through others ([`through`]),
//! listening to them ([`snoop`]), helping players ([`favors`]), setting things by hand ([`setting`]),
//! reading what is programmed
//! ([`listings`]), what others have left for them ([`messages`]) and which numbers are free ([`gaps`]),
//! bringing something new ([`loading`]), changing it ([`tinkering`]) and taking it away ([`purging`]).
//! A god can ask about a room, a creature or a thing ([`stat`]).
//! The fields of `@set` and which numbers go there are here too.
//!
//! What a field changes can hold each of its numbers, and the game can reckon with it. They are not
//! what is sensible, which is for the gods to say. `set_bounds` in act.wizard.c is the same table, with
//! the reason for each bound in the description of patch 0247.
//!
//! A [`Number`] comes only from what somebody typed, and only if it goes into the field:
//!
//! ```compile_fail,E0451
//! use game::gods::{Field, Number};
//! let far_too_high = Number { field: Field::Level, number: 256 };
//! ```

pub mod admission;
pub mod building;
pub mod events;
pub mod favors;
pub mod gaps;
pub mod judging;
pub mod last_on;
pub mod links;
pub mod listings;
pub mod loading;
pub mod messages;
pub mod meteor;
pub mod places;
pub mod powers;
pub mod purging;
pub mod raising;
pub mod seen;
pub mod setting;
pub mod show;
pub mod shutdown;
pub mod snoop;
pub mod stat;
pub mod stats;
pub mod strings;
pub mod system;
pub mod through;
pub mod tinkering;
pub mod whom;

use std::fmt;
use std::ops::RangeInclusive;

use crate::player::MOST_TRUST;
use crate::world::live::money::MOST as MOST_GOLD;
use crate::world::template::LAST_ROOM;

/// Nobody is a god in another shape, and no monster is one. Who sees whom rests on it.
const ONLY_PLAYERS: &str = "Only a player in their own body can be a god.\n\r";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    // For everybody in the game.
    Chaos,
    PlayersKill,
    FountainLevel,
    FountainGold,
    Groups,
    DeadlyAreas,
    Disaster,
    Pirates,
    CasinoBank,
    // For one.
    SeesInvisible,
    GuildLevel,
    /// The older number, that of the guild that somebody seems to be in.
    SeemsOfGuild,
    /// Their guild: see [`World::guild_of`](crate::world::live::World::guild_of).
    Guild,
    GuildFlags,
    Idle,
    Alignment,
    /// A bit for each.
    Classes,
    Experience,
    /// Of one class or all.
    Level,
    Sex,
    HitPoints,
    MostHitPoints,
    HitBonus,
    DamageBonus,
    Armor,
    Bank,
    Gold,
    Practices,
    /// A god types how many years are added, and this is how old somebody then is: [`Field::added`].
    Age,
    Strength,
    /// What somebody with a strength of 18 has on top of it.
    MoreStrength,
    Intelligence,
    Wisdom,
    Dexterity,
    Constitution,
    Charisma,
    Peaceful,
    Mana,
    Movement,
    MostMovement,
    BareHandDice,
    BareHandSides,
    Quenched,
    Full,
    Drunk,
    Trust,
    Home,
}

/// A number that goes into its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "nothing is set yet"]
pub struct Number {
    field: Field,
    number: i32,
}

/// It was no number, or one that does not go there. This is what the god reads.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "the god reads it"]
pub struct Refused {
    name: &'static str,
    goes: RangeInclusive<i64>,
}

/// A hundred times as much still fits into 32 bits, which is the most that is reckoned with.
const MOST_PERCENT: i32 = i32::MAX / 100;

impl Field {
    /// As in the C++ server.
    pub const ALL: [Field; 47] = {
        use Field::*;
        [
            Chaos,
            PlayersKill,
            FountainLevel,
            FountainGold,
            Groups,
            DeadlyAreas,
            Disaster,
            Pirates,
            CasinoBank,
            SeesInvisible,
            GuildLevel,
            SeemsOfGuild,
            Guild,
            GuildFlags,
            Idle,
            Alignment,
            Classes,
            Experience,
            Level,
            Sex,
            HitPoints,
            MostHitPoints,
            HitBonus,
            DamageBonus,
            Armor,
            Bank,
            Gold,
            Practices,
            Age,
            Strength,
            MoreStrength,
            Intelligence,
            Wisdom,
            Dexterity,
            Constitution,
            Charisma,
            Peaceful,
            Mana,
            Movement,
            MostMovement,
            BareHandDice,
            BareHandSides,
            Quenched,
            Full,
            Drunk,
            Trust,
            Home,
        ]
    };

    /// What a god types for it, and the numbers that go there.
    const fn entry(self) -> (&'static str, RangeInclusive<i32>) {
        const WORD: RangeInclusive<i32> = i16::MIN as i32..=i16::MAX as i32;
        // Effects and items add to these, and that fits, too.
        const NEARLY_A_WORD: RangeInclusive<i32> = -30_000..=30_000;
        const NEARLY_A_BYTE: RangeInclusive<i32> = 0..=100;
        const NEVER_OR_A_DAY: RangeInclusive<i32> = -1..=24;
        match self {
            Field::Chaos => ("chaos", 0..=1),
            Field::PlayersKill => ("pkill", 0..=2),
            Field::FountainLevel => ("fountlev", 0..=u8::MAX as i32),
            Field::FountainGold => ("fountgold", 0..=MOST_GOLD as i32),
            Field::Groups => ("group", 1..=2),
            Field::DeadlyAreas => ("areafx", 1..=2),
            Field::Disaster => ("disaster", 0..=5),
            Field::Pirates => ("pirate", 0..=3),
            Field::CasinoBank => ("casino", 0..=MOST_GOLD as i32),
            Field::SeesInvisible => ("seeinvis", 0..=9),
            Field::GuildLevel => ("glevel", 0..=i8::MAX as i32),
            Field::SeemsOfGuild => ("guild", 0..=i8::MAX as i32),
            Field::Guild => ("gnumber", 0..=25),
            Field::GuildFlags => ("gflags", i32::MIN..=i32::MAX),
            Field::Idle => ("timer", -1_000_000_000..=1_000_000_000),
            Field::Alignment => ("alignment", -MOST_PERCENT..=MOST_PERCENT),
            Field::Classes => ("class", 0..=u16::MAX as i32),
            Field::Experience => ("experience", 0..=i32::MAX),
            Field::Level => ("level", 0..=u8::MAX as i32),
            Field::Sex => ("sex", 0..=2),
            Field::HitPoints => ("hitpts", -MOST_PERCENT..=MOST_PERCENT),
            Field::MostHitPoints => ("mhitpts", 1..=MOST_PERCENT),
            Field::HitBonus => ("tohit", NEARLY_A_WORD),
            Field::DamageBonus => ("todam", NEARLY_A_WORD),
            Field::Armor => ("armorclass", NEARLY_A_WORD),
            Field::Bank => ("bank", 0..=MOST_GOLD as i32),
            Field::Gold => ("gold", 0..=MOST_GOLD as i32),
            Field::Practices => ("practice", 0..=i8::MAX as i32),
            Field::Age => ("age", 0..=5000),
            Field::Strength => ("str", NEARLY_A_BYTE),
            Field::MoreStrength => ("stradd", 0..=100),
            Field::Intelligence => ("int", NEARLY_A_BYTE),
            Field::Wisdom => ("wis", NEARLY_A_BYTE),
            Field::Dexterity => ("dex", NEARLY_A_BYTE),
            Field::Constitution => ("con", NEARLY_A_BYTE),
            Field::Charisma => ("chr", NEARLY_A_BYTE),
            Field::Peaceful => ("peaceful", 0..=1),
            Field::Mana => ("mana", WORD),
            Field::Movement => ("move", WORD),
            Field::MostMovement => ("maxmove", WORD),
            Field::BareHandDice => ("bhdice", 0..=i8::MAX as i32),
            Field::BareHandSides => ("bhsize", 0..=i8::MAX as i32),
            Field::Quenched => ("thirst", NEVER_OR_A_DAY),
            Field::Full => ("hunger", NEVER_OR_A_DAY),
            Field::Drunk => ("drunk", NEVER_OR_A_DAY),
            Field::Trust => ("trust", 0..=MOST_TRUST as i32),
            Field::Home => ("home", 0..=LAST_ROOM.0 as i32),
        }
    }

    pub const fn name(self) -> &'static str {
        self.entry().0
    }

    pub const fn bounds(self) -> RangeInclusive<i32> {
        self.entry().1
    }

    /// The number that a god typed for this, as one word.
    pub fn number(self, typed: &[u8]) -> Result<Number, Refused> {
        let bounds = self.bounds();
        self.between(typed, i64::from(*bounds.start())..=i64::from(*bounds.end()))
    }

    /// The number that a god typed to be added to this, of which somebody has so much.
    pub fn added(self, typed: &[u8], has: i64) -> Result<Number, Refused> {
        let bounds = self.bounds();
        let least = i64::from(*bounds.start()) - has;
        self.between(typed, least..=i64::from(*bounds.end()) - has)
    }

    fn between(self, typed: &[u8], goes: RangeInclusive<i64>) -> Result<Number, Refused> {
        let number = between(self.name(), typed, goes)?;
        Ok(Number {
            field: self,
            number,
        })
    }
}

/// The number that a god typed for this, as one word, if it is one of these: `typed_between`.
fn between(name: &'static str, typed: &[u8], goes: RangeInclusive<i64>) -> Result<i32, Refused> {
    let number = whole(typed).filter(|number| goes.contains(number));
    let number = number.and_then(|number| i32::try_from(number).ok());
    number.ok_or(Refused { name, goes })
}

/// A number and nothing else. One that is too large is the largest that there is, as `strtol` has it.
fn whole(typed: &[u8]) -> Option<i64> {
    let (sign, digits) = match typed {
        [b'-', digits @ ..] => (-1, digits),
        [b'+', digits @ ..] | digits => (1, digits),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let add = |sum: i64, digit: &u8| {
        let digit = i64::from(digit - b'0') * sign;
        sum.saturating_mul(10).saturating_add(digit)
    };
    Some(digits.iter().fold(0, add))
}

impl Number {
    pub fn field(self) -> Field {
        self.field
    }

    pub fn number(self) -> i32 {
        self.number
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (least, most) = (self.goes.start(), self.goes.end());
        write!(f, "{} goes from {least} to {most}.\n\r", self.name)
    }
}
