//! What the monsters of a kind have in common: `parse_mobile` in db.mobile.c.
//!
//! The C++ server draws numbers while it reads this file. Nothing here does: what is drawn once
//! for a kind is [`Rolled`](super::super::making::Rolled), and what is drawn for each monster is in
//! the [`Character`](super::super::live::Character).

pub use rules::flags::Immunity;
use rules::position::Position;

use super::super::code::{Coded, Sex};
use super::super::flags::{AffectFlags, Immunities, MonsterFlags};
use super::super::number::MonsterNumber;
use super::super::text::Text;
use super::Files;
use super::reader::{Findings, Reader};
use super::report::{LoadError, Oddity, Problem, Record};
use super::table::{KindRef, Numbered, Table};

/// A kind of monster, as its file has it.
///
/// Not here are the gold and the experience that the file has for it: the server reads them,
/// throws them away and works out its own, [`MonsterTemplate::gold`] and
/// [`Rolled::experience`](super::super::making::Rolled).
#[derive(Clone, Debug, PartialEq)]
pub struct MonsterTemplate {
    pub number: MonsterNumber,
    place: u16,
    pub name: Text,
    /// The words by which the index knows this kind.
    pub index_name: Text,
    pub short_description: Text,
    pub long_description: Text,
    pub description: Text,
    /// [`MonsterFlags::ISNPC`] is always set, whatever the file has.
    pub flags: MonsterFlags,
    pub affected_by: AffectFlags,
    pub alignment: i32,
    pub attacks: i16,
    pub level: u8,
    /// 20 less what the file has.
    pub hit_bonus: i16,
    /// 10 times what the file has.
    pub armor: i16,
    pub hit_points: HitPoints,
    /// Of its bare hands.
    pub damage: Dice<i8, i16>,
    /// 0 if the file has none.
    pub race: i16,
    pub position: Coded<Position>,
    pub default_position: Coded<Position>,
    pub sex: Coded<Sex>,
    pub immunity: Immunity,
    /// The same for all five.
    pub saving_throw: i16,
    pub sounds: Option<Sounds>,
}

/// Some dice, and a number that is added to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice<N, B> {
    pub count: N,
    pub sides: N,
    pub bonus: B,
}

/// The hit points of a kind, before each of its monsters gets up to a fifth more or less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitPoints {
    Fixed(i32),
    /// Thrown once for all of the kind: [`Rolled`](super::super::making::Rolled).
    Dice {
        dice: Dice<i32, i32>,
        most: Option<i32>,
    },
}

/// What a monster is heard of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sounds {
    pub in_the_room: Text,
    pub next_door: Text,
}

impl Numbered for MonsterTemplate {
    type Number = MonsterNumber;

    fn number(&self) -> MonsterNumber {
        self.number
    }
}

impl MonsterTemplate {
    /// As found in the index, including any entry hidden from a search by number.
    pub fn entry(&self) -> KindRef<MonsterNumber> {
        KindRef::at(self.number, self.place)
    }

    /// How much gold a monster of this kind has, give or take a fifth: `balance_gold`.
    pub fn gold(&self) -> i32 {
        let level = i32::from(self.level);
        ((f64::from(level) / 125.0 * 5000.0) as i32)
            .max(1)
            .min(level * 500)
    }
}

pub(super) fn load<'a>(
    files: &'a Files,
    name: &str,
    findings: &mut Findings<'a>,
) -> Result<Table<MonsterTemplate>, LoadError> {
    let mut file = Reader::open(files, name, findings)?;
    Table::load(
        &mut file,
        |number| {
            (
                MonsterNumber(number),
                Record::Monster(MonsterNumber(number)),
            )
        },
        monster,
    )
}

fn monster(
    file: &mut Reader,
    number: MonsterNumber,
    place: u16,
    index: &[u8],
) -> Result<MonsterTemplate, LoadError> {
    let (name, index_name) = file.names(index)?;
    let short_description = file.long_text()?;
    let long_description = file.long_text()?;
    let description = file.long_text()?;

    file.line("the flags of a monster")?;
    let flags = MonsterFlags(file.number("the flags of a monster")?);
    let affected_by = AffectFlags(file.bits("what a monster is affected by")?);
    let alignment = file.number("the alignment")?;
    file.skip_space();
    let letter = file.letter();
    let attacks = match letter {
        Some(b'A' | b'B' | b'L') => file.number("the number of attacks")?,
        Some(b'S' | b'N') => 0,
        // The server takes any other letter for a form of before 1990, with abilities and saving
        // throws in the file. No monster has been written like that for long.
        _ => return Err(file.error(Problem::Expected("one of the letters S, A, B, N and L"))),
    };
    let simple = letter == Some(b'S');

    file.line("the level of a monster")?;
    let level = file.number("the level")?;
    let hit_bonus = file.number::<i16>("the bonus to hit")?;
    let armor = file.number::<i16>("the armor")?;
    let hit_points = hit_points(file, simple)?;
    let damage = {
        let dice = dice(file)?;
        Dice {
            count: file.narrow("the number of dice", dice.count),
            sides: file.narrow("the sides of the dice", dice.sides),
            bonus: file.narrow("the bonus to the dice", dice.bonus),
        }
    };

    file.line("the gold of a monster")?;
    let gold: i32 = file.number("the gold")?;
    let has_race = gold == -1;
    if has_race {
        file.number::<i32>("the gold")?;
    }
    if simple {
        file.number::<i64>("the experience")?;
    } else {
        file.number::<i32>("the experience")?;
    }
    let race = if has_race {
        file.number("the race")?
    } else {
        0
    };

    file.line("the position of a monster")?;
    let position = Coded::from_number(file.number("the position")?);
    let default_position = Coded::from_number(file.number("the usual position")?);
    let (sex, immunity) = sex(file)?;
    let sounds = if letter == Some(b'L') {
        Some(Sounds {
            in_the_room: file.long_text()?,
            next_door: file.long_text()?,
        })
    } else {
        None
    };

    let worst: i16 = if simple { 10 } else { 20 };
    Ok(MonsterTemplate {
        number,
        place,
        name,
        index_name,
        short_description,
        long_description,
        description,
        flags: flags.with(MonsterFlags::ISNPC),
        affected_by,
        alignment,
        attacks,
        level,
        hit_bonus: 20i16.wrapping_sub(hit_bonus),
        armor: armor.wrapping_mul(10),
        hit_points,
        damage,
        race,
        position,
        default_position,
        sex,
        immunity,
        saving_throw: (worst - i16::from(level)).max(2),
        sounds,
    })
}

fn hit_points(file: &mut Reader, simple: bool) -> Result<HitPoints, LoadError> {
    const MOST: i32 = 32_760;
    if simple {
        let dice = dice(file)?;
        return Ok(HitPoints::Dice {
            dice: Dice {
                count: file.narrow("the number of dice", dice.count),
                sides: file.narrow("the sides of the dice", dice.sides),
                bonus: file.narrow("the bonus to the dice", dice.bonus),
            },
            most: Some(MOST),
        });
    }
    let count = file.number("the hit points")?;
    if !matches!(file.rest(), [b'd' | b'D', ..]) {
        return Ok(HitPoints::Fixed(count));
    }
    file.letter();
    let sides = file.number("the sides of the dice")?;
    if !matches!(file.rest(), [b'+' | b'-', ..]) {
        return Err(file.error(Problem::Expected("a + or a -")));
    }
    let bonus = file.number("the bonus to the dice")?;
    Ok(HitPoints::Dice {
        dice: Dice {
            count,
            sides,
            bonus,
        },
        most: None,
    })
}

/// Dice such as 2d8+10: `parse_dice` in db.utility.c. The bonus may be left out.
fn dice(file: &mut Reader) -> Result<Dice<i64, i64>, LoadError> {
    let count = file.number("the number of dice")?;
    if !matches!(file.letter(), Some(b'd' | b'D')) {
        return Err(file.error(Problem::Expected("a d")));
    }
    let sides = file.number("the sides of the dice")?;
    let bonus = match file.rest() {
        [b'+' | b'-', ..] => file.number("the bonus to the dice")?,
        [byte, ..] if !byte.is_ascii_whitespace() => {
            return Err(file.error(Problem::Expected("a + or a -")));
        }
        _ => 0,
    };
    Ok(Dice {
        count,
        sides,
        bonus,
    })
}

/// A number from 3 to 5 is a sex and says that immunities follow, on this line or the next.
fn sex(file: &mut Reader) -> Result<(Coded<Sex>, Immunity), LoadError> {
    let number: i8 = file.number("the sex")?;
    match number {
        ..3 => Ok((Coded::from_number(number), Immunity::default())),
        3..6 => {
            if matches!(file.rest(), [] | [b'\n', ..]) {
                file.line("what a monster resists")?;
            }
            let immunity = Immunity {
                resistant: Immunities(file.number("what a monster resists")?),
                immune: Immunities(file.number("what a monster is immune to")?),
                susceptible: Immunities(file.number("what a monster is susceptible to")?),
            };
            Ok((Coded::from_number(number - 3), immunity))
        }
        6.. => {
            file.note(Oddity::SexMended(number.into()));
            Ok((Sex::Neutral.into(), Immunity::default()))
        }
    }
}
