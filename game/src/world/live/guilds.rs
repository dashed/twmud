//! Which guild somebody is in: `GuildInfo::inguild` in guilds.h.
//!
//! A save has two numbers of a guild. This one is that of its
//! [`GuildPapers`](crate::save::record::GuildPapers), which the commands of the guilds write. The other
//! one is much older and decides nothing: it is the guild that somebody seems to be in, which items and
//! effects change, and only boards and `stat` ask for it. It is among the
//! [`Numbers`](crate::effects::numbers::Numbers), and nobody takes it for a [`Guild`]:
//!
//! ```compile_fail,E0308
//! use game::world::live::{CharacterId, Guild, World};
//! fn guild(world: &World, who: CharacterId) -> Option<Guild> {
//!     world.numbers_of(who).map(|numbers| numbers.guild)
//! }
//! ```

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use super::{CharacterId, World};
use crate::world::text::Text;

/// The numbers that a guild can have: `MAXGUILD`.
const NUMBERS: RangeInclusive<i32> = 1..=25;

/// The number of a guild. Whether there is one with it now, and who is in it, says
/// [`World::guild_of`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Guild(i32);

impl Guild {
    /// None for a number that no guild can have. A save can have any, and 0 is that of no guild.
    pub fn from_number(number: i32) -> Option<Guild> {
        NUMBERS.contains(&number).then_some(Guild(number))
    }

    pub fn number(self) -> i32 {
        self.0
    }
}

/// The guilds that there are, `GUILD_ACTIVE` in `guilds`, and what each is called.
#[derive(Clone, Debug, Default)]
pub(super) struct Guilds(BTreeMap<Guild, Text>);

impl World {
    /// There is this guild from now on, with this name.
    pub fn found_guild(&mut self, guild: Guild, name: Text) {
        self.guilds.0.insert(guild, name);
    }

    /// What a guild is called. Nothing if there is none with this number.
    pub fn name_of_guild(&self, guild: Guild) -> &[u8] {
        self.guilds.0.get(&guild).map_or(b"", Text::as_bytes)
    }

    /// There is no such guild any more, and whoever was in it is in none. Their save still has its
    /// number, and they are in it again if it is opened again.
    pub fn close_guild(&mut self, guild: Guild) {
        self.guilds.0.remove(&guild);
    }

    /// The guild that somebody is in, whatever shape they have. A monster is in none, whoever has
    /// borrowed it.
    pub fn guild_of(&self, who: CharacterId) -> Option<Guild> {
        let guild = Guild::from_number(self.player_of(who)?.guild.papers.number)?;
        self.guilds.0.contains_key(&guild).then_some(guild)
    }
}
