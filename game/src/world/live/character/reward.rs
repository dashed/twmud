//! Who gets experience for a kill, and how much: `DamageEpilog` and `group_gain` of the server.

use rules::experience::{self, Learned};

use super::super::super::flags::AffectFlags;
use super::life::{Death, Settled};
use super::{CharacterId, World};
use crate::class::Levels;

/// Somebody has a part in a kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    pub who: CharacterId,
    /// None for monsters and gods, who learn nothing. The kill changes their alignment all the same.
    pub learned: Option<Learned>,
}

impl World {
    /// Whoever killed gets what the dead were worth, and shares it with their group in the order of
    /// the list. Nobody gets anything for a player. For `is_god` see [`World::learn`].
    pub fn reward(
        &mut self,
        death: Death,
        killer: CharacterId,
        is_god: impl Fn(CharacterId) -> bool,
    ) -> (Settled, Vec<Reward>) {
        let shares = self.shares(death.who(), killer);
        let rewards = shares.into_iter().map(|(who, by)| Reward {
            who,
            learned: self.learn(who, by, &is_god),
        });
        let rewards = rewards.collect();
        (death.unrewarded(), rewards)
    }

    fn shares(&self, dead: CharacterId, killer: CharacterId) -> Vec<(CharacterId, i32)> {
        let Some(dead) = self.character(dead) else {
            return Vec::new();
        };
        if dead.is_player() || self.character(killer).is_none() {
            return Vec::new();
        }
        let worth = dead.life().experience();
        if !self.is_grouped(killer) {
            return vec![(killer, experience::alone(worth))];
        }
        let leader = self.leader(killer).unwrap_or(killer);
        if self.followers(leader).next().is_none() || !self.is_grouped(leader) {
            return vec![(leader, experience::whole(worth))];
        }
        let room = self.room_of(killer);
        let is_here = |who: &CharacterId| self.is_grouped(*who) && self.room_of(*who) == room;
        let levels = |who: CharacterId| {
            let who = self.character(who)?;
            who.is_player().then(|| who.life().levels())
        };
        // A monster that leads has no part in the sum, and is one of them all the same.
        let players = self.followers(leader).filter(|who| levels(*who).is_some());
        let here: Vec<_> = [leader]
            .into_iter()
            .chain(players)
            .filter(is_here)
            .collect();
        let group = here.iter().filter_map(|who| levels(*who));
        let group = group.fold(Group::default(), Group::with);
        let share = |who| levels(who).map_or(0, |levels| group.share(worth, levels));
        here.into_iter().map(|who| (who, share(who))).collect()
    }

    fn is_grouped(&self, who: CharacterId) -> bool {
        let flags = self.flags_of(who);
        flags.is_some_and(|flags| flags.affected.has(AffectFlags::GROUP))
    }
}

/// The players of a group who are where the monster died.
#[derive(Clone, Copy, Debug, Default)]
struct Group {
    players: u32,
    /// The sum of what they count as, and the highest of it.
    levels: u32,
    highest: u8,
}

impl Group {
    /// In a group, everybody counts as at least of this level: `min_level`.
    const LEAST: u8 = 50;

    fn counts_as(player: Levels) -> u8 {
        player.learner().average().max(Group::LEAST)
    }

    fn with(self, player: Levels) -> Group {
        let level = Group::counts_as(player);
        Group {
            players: self.players + 1,
            levels: self.levels + u32::from(level),
            highest: self.highest.max(level),
        }
    }

    /// What one of them gains for the kill. The more they are, the more there is for all together,
    /// and whoever is of a lower level than the highest gets less.
    ///
    /// The server counts in floating point numbers and cuts off what is behind the point, twice.
    /// Whole numbers would give some one point more.
    fn share(self, worth: i64, player: Levels) -> i32 {
        let players = i64::from(self.players);
        let highest = f64::from(self.highest);
        let all = worth.saturating_mul(players * players - players + 4) / 3;
        let even = all as f64 * f64::from(self.levels) / ((players * players) as f64 * highest);
        let part = f64::from(Group::counts_as(player)) / highest;
        experience::whole((even.trunc() * (part * part)) as i64)
    }
}
