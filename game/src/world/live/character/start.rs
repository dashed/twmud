//! What a player becomes with each level, and what somebody has who plays for the first time:
//! `advance_level` in db.player.c and `do_start` in act.wizard.c.

use super::super::World;
use super::{CharacterId, Conditions, Player, Who};
use crate::calendar::UnixTime;
use crate::class::Class;
use crate::class::rise::Riser;
use crate::random::Random;
use crate::save::record::Tongues;
use crate::save::{Skill, Skills};
use crate::world::flags::PlayerFlags;

/// `GetMaxLevel` at which the old rule for hit points counts for whoever has none: `hpsystem`.
const OLD_FROM: u8 = 28;
/// The town in which everybody begins, which is the number of the room, too.
const START: i32 = 1800;
const NO_ARMOR: i16 = 200;
/// `TRUST_GOD`: whoever has more is never hungry.
const TRUST_OF_A_GOD: i8 = 6;
/// `TRUST_IMP`: whoever has this knows all.
const TRUST_OF_AN_IMP: i8 = 9;

/// Whoever begins to play, by what the world does not know.
#[derive(Clone, Copy, Debug)]
pub struct Beginner {
    pub now: UnixTime,
    /// Their client shows colors.
    pub sees_colors: bool,
}

impl World {
    /// One level more in this class. What they never had before brings hit points and practices, and
    /// a monk hits better. Says which level it is now, or nothing for whoever is gone or no player
    /// in their own body.
    pub fn gains_a_level(
        &mut self,
        who: CharacterId,
        class: Class,
        random: &mut impl Random,
    ) -> Option<u8> {
        let place = class as usize;
        let character = self.characters.get_mut(who)?;
        let highest = character.life.level();
        let Who::Player(_, player) = &mut character.who else {
            return None;
        };
        let learned = &mut player.learned;
        if learned.hit_point_rule == 0 {
            learned.hit_point_rule = if highest < OLD_FROM { 1 } else { 2 };
        }
        let level = character.life.rises(class);
        let is_new = level > learned.highest[place];
        let rule = learned.hit_point_rule;
        if is_new {
            learned.highest[place] = level;
            let (classes, abilities) = (self.classes_of(who)?, self.abilities_of(who)?);
            let riser = Riser {
                class,
                level,
                classes,
                constitution: abilities.constitution(),
                wisdom: abilities.wisdom(),
                rule,
            };
            let points = riser.hit_points(random);
            let character = self.characters.get_mut(who)?;
            let own = character.causes.own_mut();
            own.most_hit_points = own.most_hit_points.wrapping_add(points);
            if let Who::Player(_, player) = &mut character.who {
                player.hands.train(class, level);
                player.learned.practices = riser.practices(player.learned.practices);
            }
        }
        let character = self.characters.get_mut(who)?;
        if character.player().is_some_and(Player::is_god) {
            character.conditions = Conditions::new(-1, -1, -1);
        }
        self.takes_title(who);
        Some(level)
    }

    /// They have the first level of each of their classes by now, and get what everybody has who
    /// begins. What they were given before, but their race, abilities and looks, is gone. False for
    /// whoever is gone or no player in their own body.
    ///
    /// Their hit points, mana and movement are not here: how many they can have depends on where
    /// they are.
    pub(crate) fn begins(
        &mut self,
        who: CharacterId,
        beginner: Beginner,
        random: &mut impl Random,
    ) -> bool {
        let Some(abilities) = self.abilities_of(who) else {
            return false;
        };
        let more_movement = i32::from(abilities.constitution()) + random.number(1, 20) - 9;
        let Some(character) = self.characters.get_mut(who) else {
            return false;
        };
        let Who::Player(_, player) = &mut character.who else {
            return false;
        };
        character.life.has_learned_nothing();
        let own = character.causes.own_mut();
        own.most_hit_points = 10;
        own.more_mana = 0;
        own.more_movement = more_movement as i16;
        own.armor = NO_ARMOR;
        own.saving_throws = [0; 5];

        let trust = player.rank.trust;
        player.home.town = START;
        player.account.played = 0;
        player.account.logon = beginner.now.0;
        player.learned.tongues = Tongues::default();
        player.learned.practices = 0;
        player.learned.skills = match trust >= TRUST_OF_AN_IMP {
            false => Skills::default(),
            true => {
                let skill = Skill {
                    learned: 100,
                    recognised: false,
                };
                std::iter::repeat_n(skill, Skills::MOST).collect()
            }
        };
        let flags = PlayerFlags::ECHO
            .with(PlayerFlags::WIMPY)
            .with(PlayerFlags::AUTOEXIT);
        player.settings.flags = match beginner.sees_colors {
            true => flags.with(PlayerFlags::COLOR),
            false => flags,
        };
        let need = if trust > TRUST_OF_A_GOD { -1 } else { 24 };
        character.conditions = Conditions::new(0, need, need);
        true
    }
}
