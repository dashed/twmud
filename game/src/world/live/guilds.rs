//! Which guilds there are, what each has, and in which of them somebody is: `struct Guild` and
//! `GuildInfo` in guilds.h.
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

use rules::progress::Given;

pub mod log;

use self::log::{Deed, Log};
use super::money::{CannotPay, Purse};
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

    /// Every number that a guild can have.
    pub fn all() -> impl Iterator<Item = Guild> {
        NUMBERS.map(Guild)
    }
}

/// What somebody has just brought to a guild, or taken from it. It can be undone once.
#[derive(Debug)]
#[must_use = "it stays so once the files have it, and is undone if they cannot be written"]
pub(crate) enum Moved {
    Experience {
        who: CharacterId,
        guild: Guild,
        given: Given,
    },
    Gold {
        from: Purse,
        to: Purse,
        amount: u32,
    },
}

/// What a guild is and has, but for its gold, which is in [`Purse::Guild`](super::money::Purse::Guild).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Charter {
    pub name: Text,
    pub description: Text,
    pub experience: i64,
    /// Nothing uses these two.
    pub spells: i32,
    pub skills: i32,
}

/// A guild as a file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub guild: Guild,
    pub is_open: bool,
    pub about: Charter,
    /// Less than nothing if the guild has debts.
    pub gold: i64,
}

/// What somebody is in their guild.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Role {
    Member = 0,
    /// `GUILD_GM`
    Master = 1,
    /// `GUILD_ASSISTANT`
    Assistant = 2,
}

#[derive(Clone, Debug)]
struct Entry {
    /// `GUILD_ACTIVE`, or else `GUILD_DELETED`.
    is_open: bool,
    about: Charter,
}

/// The table `guilds`, and the list of what was brought and taken.
#[derive(Clone, Debug, Default)]
pub(super) struct Guilds {
    /// Whether the game has guilds: [`World::open_guilds`].
    are_there: bool,
    all: BTreeMap<Guild, Entry>,
    log: Log,
    /// Whether their file may lack some of this: [`World::are_guilds_written`].
    is_behind: bool,
}

impl World {
    /// The game has guilds from now on, and these: `bootguilds`. Before, there is none, and nobody can
    /// found one.
    ///
    /// # Errors
    ///
    /// One of them has more gold than there can be. The reader of the file lets none through.
    pub fn open_guilds(&mut self, records: Vec<Record>, log: Log) -> Result<(), CannotPay> {
        self.guilds = Guilds {
            are_there: true,
            all: BTreeMap::new(),
            log,
            is_behind: false,
        };
        for record in records {
            let entry = Entry {
                is_open: record.is_open,
                about: record.about,
            };
            self.guilds.all.insert(record.guild, entry);
            self.guild_comes_with(record.guild, record.gold)?;
        }
        Ok(())
    }

    /// There is this guild from now on, with this name and nothing else.
    pub fn found_guild(&mut self, guild: Guild, name: Text) {
        let about = Charter {
            name,
            ..Charter::default()
        };
        let entry = Entry {
            is_open: true,
            about,
        };
        self.guilds.all.insert(guild, entry);
    }

    /// Each guild that there is or was since the start, and whether it is open.
    pub fn guilds(&self) -> impl Iterator<Item = (Guild, bool, &Charter)> {
        let all = self.guilds.all.iter();
        all.map(|(guild, entry)| (*guild, entry.is_open, &entry.about))
    }

    /// The first number that no guild has, if the game has guilds and there is one.
    pub fn free_guild(&self) -> Option<Guild> {
        let is_free = |guild: &Guild| !self.guilds.all.contains_key(guild);
        Guild::all().find(is_free).filter(|_| self.guilds.are_there)
    }

    pub fn is_guild_open(&self, guild: Guild) -> bool {
        self.guilds.all.get(&guild).is_some_and(|is| is.is_open)
    }

    /// Also a closed one. None if there is none with this number.
    pub fn about_guild(&self, guild: Guild) -> Option<&Charter> {
        self.guilds.all.get(&guild).map(|entry| &entry.about)
    }

    pub fn about_guild_mut(&mut self, guild: Guild) -> Option<&mut Charter> {
        let entry = self.guilds.all.get_mut(&guild);
        entry.map(|entry| &mut entry.about)
    }

    /// What a guild is called. Nothing if there is none with this number.
    pub fn name_of_guild(&self, guild: Guild) -> &[u8] {
        let about = self.about_guild(guild);
        about.map_or(b"", |about| about.name.as_bytes())
    }

    /// The first that is called so, in capital letters. Also a closed one.
    pub fn guild_called(&self, name: &[u8]) -> Option<Guild> {
        let name = name.to_ascii_uppercase();
        let mut all = self.guilds();
        all.find_map(|(guild, _, about)| (about.name.as_bytes() == name).then_some(guild))
    }

    /// There is no such guild any more, and whoever was in it is in none. Their save still has its
    /// number, and they are in it again if it is opened again.
    pub fn close_guild(&mut self, guild: Guild) {
        self.sets_guild(guild, false);
    }

    /// A closed guild is there again, with all that it had.
    pub fn reopen_guild(&mut self, guild: Guild) {
        self.sets_guild(guild, true);
    }

    fn sets_guild(&mut self, guild: Guild, is_open: bool) {
        if let Some(entry) = self.guilds.all.get_mut(&guild) {
            entry.is_open = is_open;
        }
    }

    /// Whether it is certain that their file has all that they have, or had when it was written.
    pub fn are_guilds_written(&self) -> bool {
        !self.guilds.is_behind
    }

    pub(crate) fn guilds_are_written(&mut self, is_certain: bool) {
        self.guilds.is_behind = !is_certain;
    }

    /// Somebody brings a guild gold or experience, or takes gold of it. None, and nothing changes, if
    /// there is not so much, or no room for it, or if one of the two is not there.
    pub(crate) fn does_at_bank(
        &mut self,
        who: CharacterId,
        guild: Guild,
        deed: Deed,
        amount: u32,
    ) -> Option<Moved> {
        let (hand, purse) = (Purse::Hand(who), Purse::Guild(guild));
        let (from, to) = match deed {
            Deed::BringsExperience => {
                let given = self.brings_experience(who, guild, amount)?;
                return Some(Moved::Experience { who, guild, given });
            }
            Deed::BringsGold => (hand, purse),
            Deed::TakesGold => (purse, hand),
        };
        self.pay(from, to, amount).ok()?;
        Some(Moved::Gold { from, to, amount })
    }

    /// It is as if they had not done that just now.
    pub(crate) fn undoes_at_bank(&mut self, moved: Moved) {
        match moved {
            Moved::Experience { who, guild, given } => {
                if let Some(about) = self.about_guild_mut(guild) {
                    about.experience -= i64::from(given.amount());
                }
                self.has_back(who, given);
            }
            Moved::Gold { from, to, amount } => self.pay_back(from, to, amount),
        }
    }

    /// Somebody gives a guild so much of their experience. None, and nothing changes, if they have
    /// less, if there is no room for it, or if one of the two is not there.
    fn brings_experience(&mut self, who: CharacterId, to: Guild, amount: u32) -> Option<Given> {
        let has = self.about_guild(to)?.experience;
        let will_have = has.checked_add(amount.into())?;
        let given = self.gives_away(who, amount)?;
        if let Some(about) = self.about_guild_mut(to) {
            about.experience = will_have;
        }
        Some(given)
    }

    /// A god takes so much from a guild, or gives it some with a number below 0. False, and nothing
    /// changes, if it has less.
    pub(crate) fn charge_experience(&mut self, guild: Guild, amount: i32) -> bool {
        let Some(about) = self.about_guild_mut(guild) else {
            return false;
        };
        let has_it = about.experience >= amount.into();
        if has_it {
            about.experience = about.experience.saturating_sub(amount.into());
        }
        has_it
    }

    pub fn log_of_guilds(&self) -> &Log {
        &self.guilds.log
    }

    pub(crate) fn log_of_guilds_mut(&mut self) -> &mut Log {
        &mut self.guilds.log
    }

    /// The guild that somebody is in, whatever shape they have. A monster is in none, whoever has
    /// borrowed it.
    pub fn guild_of(&self, who: CharacterId) -> Option<Guild> {
        let guild = Guild::from_number(self.player_of(who)?.guild.papers.number)?;
        self.is_guild_open(guild).then_some(guild)
    }

    /// What somebody is in their guild, whether it is open or not. None for whoever has papers that say
    /// something else, and for monsters.
    pub fn role_of(&self, who: CharacterId) -> Option<Role> {
        let flags = self.player_of(who)?.guild.papers.flags;
        let all = [Role::Member, Role::Master, Role::Assistant];
        all.into_iter().find(|role| *role as i32 == flags)
    }

    /// Somebody is in this guild from now on, whatever they were before. None is that of nobody.
    /// Nothing for a monster.
    pub(crate) fn enters_guild(&mut self, who: CharacterId, guild: Option<Guild>, role: Role) {
        if let Some(player) = self.player_mut(who) {
            player.guild.papers.number = guild.map_or(0, Guild::number);
            player.guild.papers.flags = role as i32;
        }
    }

    /// Somebody is a member like any other in whatever guild they are.
    pub(crate) fn loses_role(&mut self, who: CharacterId) {
        if let Some(player) = self.player_mut(who) {
            player.guild.papers.flags = Role::Member as i32;
        }
    }
}
