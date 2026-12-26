//! SwitchStuff in magicutils.c carries guildinfo between bodies. The old guild_level,
//! which a god can also change on a monster, stays in the body where it was set.

use super::super::guilds::{Guild, Role};
use super::super::{CharacterId, World};
use super::player::GuildRank;
use super::{Character, Who};
use crate::save::record::GuildPapers;

pub(crate) enum GuildEntry {
    Level(i8),
    Number(i32),
    Flags(i32),
}

impl Character {
    fn local_rank(&self) -> &GuildRank {
        match &self.who {
            Who::Player(_, player) => &player.guild,
            Who::Monster(monster) | Who::Shape(monster) => &monster.guild,
        }
    }

    fn local_rank_mut(&mut self) -> &mut GuildRank {
        match &mut self.who {
            Who::Player(_, player) => &mut player.guild,
            Who::Monster(monster) | Who::Shape(monster) => &mut monster.guild,
        }
    }

    pub(crate) fn guild_level(&self) -> i8 {
        self.local_rank().level
    }
}

impl World {
    /// A shape uses its owner's papers. A borrowed monster keeps its own.
    pub(crate) fn guild_papers(&self, who: CharacterId) -> Option<&GuildPapers> {
        Some(&self.character(self.whose(who))?.local_rank().papers)
    }

    fn guild_papers_mut(&mut self, who: CharacterId) -> Option<&mut GuildPapers> {
        let own = self.whose(who);
        Some(&mut self.characters.get_mut(own)?.local_rank_mut().papers)
    }

    pub(crate) fn has_papers(&mut self, who: CharacterId, entry: GuildEntry) {
        match entry {
            GuildEntry::Level(level) => {
                if let Some(body) = self.characters.get_mut(who) {
                    body.local_rank_mut().level = level;
                }
            }
            GuildEntry::Number(number) => {
                if let Some(papers) = self.guild_papers_mut(who) {
                    papers.number = number;
                }
            }
            GuildEntry::Flags(flags) => {
                if let Some(papers) = self.guild_papers_mut(who) {
                    papers.flags = flags;
                }
            }
        }
    }

    /// Somebody is in this guild from now on. None means they have left it.
    pub(crate) fn enters_guild(&mut self, who: CharacterId, guild: Option<Guild>, role: Role) {
        if let Some(papers) = self.guild_papers_mut(who) {
            papers.number = guild.map_or(0, Guild::number);
            papers.flags = role as i32;
        }
    }

    pub(crate) fn loses_role(&mut self, who: CharacterId) {
        if let Some(papers) = self.guild_papers_mut(who) {
            papers.flags = Role::Member as i32;
        }
    }
}
