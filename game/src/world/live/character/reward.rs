//! Who gets experience for a kill, and how much: `DamageEpilog` and `group_gain` of the server.

use rules::experience::{self, Learned};
use rules::morals;

use super::life::{Death, Settled};
use super::{CharacterId, World};
use crate::class::{Class, Levels};

/// Somebody has a part in a kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    pub who: CharacterId,
    /// None for monsters and gods, who learn nothing.
    pub learned: Option<Learned>,
}

impl World {
    /// Whoever killed gets what the dead were worth, and shares it with their group in the order of
    /// the list. Whoever has a part in it and plays, a god too, is better or worse for it, by whom they
    /// killed. Nothing comes of the death of a player.
    pub fn reward(&mut self, death: Death, killer: CharacterId) -> (Settled, Vec<Reward>) {
        let shares = self.shares(death.who(), killer);
        let dead = self.character(death.who());
        let dead = dead.map_or(0, |dead| dead.traits().alignment);
        let rewards = shares.into_iter().map(|(who, by)| {
            let learned = self.learn(who, by);
            self.has_killed_one_who_stood(who, dead);
            Reward { who, learned }
        });
        let rewards = rewards.collect();
        (death.unrewarded(), rewards)
    }

    fn has_killed_one_who_stood(&mut self, who: CharacterId, dead: i32) {
        let classes = self.classes_of(who);
        let is_paladin = classes.is_some_and(|classes| classes.set.has(Class::Paladin));
        if let Some(who) = self.characters.get_mut(who)
            && who.is_player()
        {
            who.traits.alignment = morals::after_a_kill(who.traits.alignment, dead, is_paladin);
        }
    }

    fn shares(&self, dead: CharacterId, killer: CharacterId) -> Vec<(CharacterId, i32)> {
        let Some(dead) = self.character(dead) else {
            return Vec::new();
        };
        if dead.is_player() || self.character(killer).is_none() {
            return Vec::new();
        }
        let worth = dead.life().experience();
        let Some(group) = self.group_of(killer) else {
            return vec![(killer, experience::alone(worth))];
        };
        let leader = group.leader;
        if self.followers(leader).next().is_none() || !group.has(leader) {
            return vec![(leader, experience::whole(worth))];
        }
        let room = self.room_of(killer);
        let levels = |who: CharacterId| {
            let who = self.character(who)?;
            who.is_player().then(|| who.life().levels())
        };
        // A monster that leads has no part in the sum, and is one of them all the same.
        let shares = |who: &CharacterId| *who == leader || levels(*who).is_some();
        let here = group.members.into_iter();
        let here = here.filter(|who| shares(who) && self.room_of(*who) == room);
        let here: Vec<_> = here.collect();
        let players = here.iter().filter_map(|who| levels(*who));
        let hunters = players.fold(Hunters::default(), Hunters::with);
        let share = |who| levels(who).map_or(0, |levels| hunters.share(worth, levels));
        here.into_iter().map(|who| (who, share(who))).collect()
    }
}

/// The players of a group who are where the monster died.
#[derive(Clone, Copy, Debug, Default)]
struct Hunters {
    players: u32,
    /// The sum of what they count as, and the highest of it.
    levels: u32,
    highest: u8,
}

impl Hunters {
    /// In a group, everybody counts as at least of this level: `min_level`.
    const LEAST: u8 = 50;

    fn counts_as(player: Levels) -> u8 {
        player.learner().average().max(Hunters::LEAST)
    }

    fn with(self, player: Levels) -> Hunters {
        let level = Hunters::counts_as(player);
        Hunters {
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
        let part = f64::from(Hunters::counts_as(player)) / highest;
        experience::whole((even.trunc() * (part * part)) as i64)
    }
}
