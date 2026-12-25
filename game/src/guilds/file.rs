//! `guilds.dat`: the guilds, each in eight lines, and `69` behind the last one. `read_guilds` and
//! `write_guilds` in guilds.c.

use std::fmt;

use crate::world::live::guilds::Record;
use crate::world::live::money::Purse;
use crate::world::live::{Charter, Guild, World};
use crate::world::text::Text;

/// The longest name, and the longest description. The server cuts what is longer.
pub const LONGEST_NAME: usize = 8;
pub const LONGEST_DESCRIPTION: usize = 30;
/// More gold than any guild can have come to, and few enough to be counted out in one moment.
const MOST_GOLD: i64 = 1_000_000_000_000;

const EMPTY: i64 = 1 << 0;
const OPEN: i64 = 1 << 1;
const DELETED: i64 = 1 << 2;
/// Behind the last guild.
const END: &str = "69";

/// Why nobody can read it. The C++ server reads on, and writes only what it has understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Damaged {
    /// From 1 on.
    pub line: usize,
    pub why: &'static str,
}

impl fmt::Display for Damaged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "guilds.dat, line {}: {}", self.line, self.why)
    }
}

/// The lines, and how many have been read.
struct Lines<'a, I: Iterator<Item = &'a [u8]>>(std::iter::Enumerate<I>, usize);

impl<'a, I: Iterator<Item = &'a [u8]>> Lines<'a, I> {
    fn next(&mut self) -> Result<&'a [u8], Damaged> {
        let Some((n, line)) = self.0.next() else {
            self.1 += 1;
            return Err(self.is_wrong("it breaks off"));
        };
        self.1 = n + 1;
        Ok(line.strip_suffix(b"\r").unwrap_or(line))
    }

    fn number(&mut self) -> Result<i64, Damaged> {
        let line = std::str::from_utf8(self.next()?).ok();
        let number = line.and_then(|line| line.trim().parse().ok());
        number.ok_or_else(|| self.is_wrong("no number"))
    }

    fn small(&mut self) -> Result<i32, Damaged> {
        let number = self.number()?;
        i32::try_from(number).map_err(|_| self.is_wrong("too large a number"))
    }

    fn text(&mut self, most: usize) -> Result<Text, Damaged> {
        let line = self.next()?;
        Ok(line[..line.len().min(most)].into())
    }

    fn is_wrong(&self, why: &'static str) -> Damaged {
        Damaged { line: self.1, why }
    }
}

/// The guilds in the file.
///
/// # Errors
///
/// It breaks off, or has what no guild can have.
pub fn read(file: &[u8]) -> Result<Vec<Record>, Damaged> {
    let mut lines = Lines(file.split(|byte| *byte == b'\n').enumerate(), 0);
    let mut records = Vec::new();
    loop {
        let number = lines.small()?;
        if number.to_string() == END {
            return Ok(records);
        }
        let guild = Guild::from_number(number);
        let guild = guild.ok_or_else(|| lines.is_wrong("no guild can have this number"))?;
        if records.iter().any(|is: &Record| is.guild == guild) {
            return Err(lines.is_wrong("this guild was there before"));
        }
        let state = lines.number()?;
        if ![EMPTY, OPEN, DELETED].contains(&state) {
            return Err(lines.is_wrong("no guild is like that"));
        }
        let name = lines.text(LONGEST_NAME)?;
        let description = lines.text(LONGEST_DESCRIPTION)?;
        let gold = lines.number()?;
        if !(-MOST_GOLD..=MOST_GOLD).contains(&gold) {
            return Err(lines.is_wrong("more gold than there can be"));
        }
        let record = Record {
            guild,
            is_open: state == OPEN,
            gold,
            about: Charter {
                name,
                description,
                experience: lines.number()?,
                spells: lines.small()?,
                skills: lines.small()?,
            },
        };
        if state != EMPTY {
            records.push(record);
        }
    }
}

/// What the file is to have. A closed guild is not in it, and is gone when the server ends.
pub fn write(world: &World) -> Vec<u8> {
    let mut file = Vec::new();
    for (guild, _, about) in world.guilds().filter(|(_, is_open, _)| *is_open) {
        let gold = world.gold_in(Purse::Guild(guild)).unwrap_or_default();
        let number = guild.number();
        file.extend(format!("{number}\n{OPEN}\n").as_bytes());
        for text in [&about.name, &about.description] {
            file.extend_from_slice(text.as_bytes());
            file.push(b'\n');
        }
        let Charter {
            experience,
            spells,
            skills,
            ..
        } = about;
        file.extend(format!("{gold}\n{experience}\n{spells}\n{skills}\n").as_bytes());
    }
    file.extend_from_slice(END.as_bytes());
    file.push(b'\n');
    file
}
