//! What a player becomes with each level, and what somebody has who plays for the first time:
//! `advance_level` in db.player.c and `do_start` in act.wizard.c.

use super::super::World;
use rules::progress::CannotRise;

use super::{CharacterId, Conditions, Life, Who};
use crate::calendar::UnixTime;
use crate::class::Class;
use crate::class::rise::Riser;
use crate::random::Random;
use crate::save::record::Tongues;
use crate::save::{Skill, Skills};
use crate::world::flags::PlayerFlags;
use crate::world::number::RoomNumber;
use crate::world::trust::{self, Trust};

/// `GetMaxLevel` at which the old rule for hit points counts for whoever has none: `hpsystem`.
const OLD_FROM: u8 = 28;
/// Nobody has any armor, and less of the number is more of it.
pub(crate) const NO_ARMOR: i16 = 200;

/// Whoever begins to play, by what the world does not know.
#[derive(Clone, Copy, Debug)]
pub struct Beginner {
    pub now: UnixTime,
    /// Their client shows colors.
    pub sees_colors: bool,
}

impl World {
    /// One level more in this class for nothing, as for whoever begins to play, with all that comes of it. Says
    /// which level it is now. None for whoever is gone or no player in their own body.
    pub fn gains_a_level(
        &mut self,
        who: CharacterId,
        class: Class,
        random: &mut impl Random,
    ) -> Option<u8> {
        let life = self.own_life(who)?;
        let highest = life.level();
        let level = life.rises(class);
        self.has_risen(who, class, (highest, level), random);
        Some(level)
    }

    /// The same for the experience that it takes. Nothing changes if they cannot rise so.
    pub fn earns_a_level(
        &mut self,
        who: CharacterId,
        class: Class,
        random: &mut impl Random,
    ) -> Option<Result<u8, CannotRise>> {
        let life = self.own_life(who)?;
        let highest = life.level();
        let earned = life.earns_a_level(class);
        if let Ok(level) = earned {
            self.has_risen(who, class, (highest, level), random);
        }
        Some(earned)
    }

    /// That of a player in their own body.
    fn own_life(&mut self, who: CharacterId) -> Option<&mut Life> {
        let is = self.characters.get_mut(who)?;
        matches!(is.who, Who::Player(..)).then_some(&mut is.life)
    }

    /// They have this level in this class now, and the first number was the highest of all of theirs before.
    /// What they never had before brings hit points and practices, and a monk hits better.
    fn has_risen(
        &mut self,
        who: CharacterId,
        class: Class,
        (highest, level): (u8, u8),
        random: &mut impl Random,
    ) {
        let place = class as usize;
        let (classes, abilities) = (self.classes_of(who), self.abilities_of(who));
        let (Some(classes), Some(abilities)) = (classes, abilities) else {
            return;
        };
        let Some(character) = self.characters.get_mut(who) else {
            return;
        };
        let Who::Player(_, player) = &mut character.who else {
            return;
        };
        let learned = &mut player.learned;
        if learned.hit_point_rule == 0 {
            learned.hit_point_rule = if highest < OLD_FROM { 1 } else { 2 };
        }
        if level > learned.highest[place] {
            learned.highest[place] = level;
            let riser = Riser {
                class,
                level,
                classes,
                constitution: abilities.constitution(),
                wisdom: abilities.wisdom(),
                rule: learned.hit_point_rule,
            };
            let own = character.causes.own_mut();
            own.most_hit_points = own.most_hit_points.wrapping_add(riser.hit_points(random));
            player.hands.train(class, level);
            learned.practices = riser.practices(learned.practices);
        }
        if player.is_god() {
            character.conditions = Conditions::new(-1, -1, -1);
        }
        self.takes_title(who);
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

        let own_trust = Trust::from_number(player.rank.trust);
        player.home.town = RoomNumber::PHOENIX.0 as i32;
        player.account.played = 0;
        player.account.logon = beginner.now.0;
        player.learned.tongues = Tongues::default();
        player.learned.practices = 0;
        // Such a god knows all.
        player.learned.skills = match own_trust >= trust::IMPLEMENTOR {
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
        // A high god is never hungry.
        let need = if own_trust > trust::GOD { -1 } else { 24 };
        character.conditions = Conditions::new(0, need, need);
        true
    }
}
