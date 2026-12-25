//! Who has brought a guild gold or experience, and who has taken some: `guildlog` in guilds.c.

use super::Guild;
use crate::world::text::Text;

/// So many are kept: `MAXGUILDLOG`. The older half goes when there is one more.
const MOST: usize = 500;
/// The longest name that has room.
const LONGEST_NAME: usize = 19;

/// What somebody has done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Deed {
    BringsExperience = 1,
    BringsGold = 2,
    TakesGold = 3,
}

/// A file can have numbers that mean nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: Text,
    /// A [`Deed`].
    pub deed: i32,
    pub amount: i32,
    pub guild: i32,
}

impl Entry {
    pub fn is_of(&self, guild: Guild) -> bool {
        self.guild == guild.number()
    }

    pub fn of_guild(&self) -> Option<Guild> {
        Guild::from_number(self.guild)
    }
}

/// From the oldest to the last. The server never shows the first of them, which is empty in a new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log(Vec<Entry>);

impl Default for Log {
    fn default() -> Log {
        Log(vec![Entry::default()])
    }
}

impl Log {
    /// Those of a file, as far as there is room for them.
    pub fn of(mut entries: Vec<Entry>) -> Log {
        entries.truncate(MOST + 1);
        for entry in &mut entries {
            entry.name = cut(entry.name.as_bytes());
        }
        Log(entries)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// The last one first.
    pub fn latest(&self) -> impl Iterator<Item = &Entry> {
        self.0.iter().skip(1).rev()
    }

    pub fn add(&mut self, name: &[u8], deed: Deed, amount: u32, guild: Guild) {
        if self.0.len() > MOST {
            self.0.drain(..MOST / 2);
        }
        self.0.push(Entry {
            name: cut(name),
            deed: deed as i32,
            amount: amount as i32,
            guild: guild.number(),
        });
    }
}

fn cut(name: &[u8]) -> Text {
    name[..name.len().min(LONGEST_NAME)].into()
}
