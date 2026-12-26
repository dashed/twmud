//! What a god gives a player, or takes from them, for good: `exp`, `restore` and `reincarnate` in act.wizard.c.

use super::super::World;
use super::conditions::Condition;
use super::{CharacterId, Conditions, Energy, Who};
use crate::class::{Class, ClassSet};
use crate::save::{Skill, Skills};
use rules::effects::numbers::{Numbers, Strength};
use rules::life::Living;

pub use rules::progress::TooEarly;

/// Nobody has more of an ability, nor knows a skill better.
const BEST: i8 = 25;
const ALL_PERCENT: i16 = 100;

impl World {
    /// So much experience more, or less. False, and nothing changes, if a god does not give it: see
    /// [`Progress::is_granted`](rules::progress::Progress::is_granted).
    #[must_use = "the god reads whether they got it"]
    pub(crate) fn is_granted(&mut self, who: CharacterId, by: i64) -> bool {
        let who = self.characters.get_mut(who);
        who.is_some_and(|who| who.life.is_granted(by))
    }

    /// They are neither hungry nor thirsty. A god never is again.
    pub(crate) fn is_fed(&mut self, who: CharacterId) {
        let Some(is) = self.characters.get_mut(who) else {
            return;
        };
        let drunk = is.conditions.of(Condition::Drunk);
        if is.player().is_some_and(|player| player.is_god()) {
            is.conditions = Conditions::new(drunk, -1, -1);
            return;
        }
        for which in [Condition::Full, Condition::Quenched] {
            // Whoever never needs it stays so.
            let _ = self.gain_condition(who, which, 2 * 24);
        }
    }

    /// They know everything, and nobody has better abilities.
    pub(crate) fn has_every_gift(&mut self, who: CharacterId) {
        let Some(numbers) = self.numbers_of(who) else {
            return;
        };
        let player = self.characters.get_mut(who).map(|is| &mut is.who);
        let Some(Who::Player(_, player)) = player else {
            return;
        };
        let skill = Skill {
            learned: ALL_PERCENT as u8,
            recognised: true,
        };
        player.learned.skills = std::iter::repeat_n(skill, Skills::MOST).collect();
        let now = Numbers {
            strength: Strength {
                points: BEST,
                percent: ALL_PERCENT,
            },
            intelligence: BEST,
            wisdom: BEST,
            dexterity: BEST,
            constitution: BEST,
            charisma: BEST,
            ..numbers
        };
        self.is_seen_as(who, now);
    }

    /// They begin with level 1 in what they are and in a new class, have learned nothing, and cannot practice.
    /// What they have besides is as before, until [`World::is_weaker`]. Nothing changes for whoever cannot, nor
    /// for monsters.
    pub(crate) fn begins_again(&mut self, who: CharacterId, class: Class) -> Result<(), TooEarly> {
        let Some(is) = self.characters.get_mut(who) else {
            return Ok(());
        };
        let Who::Player(_, player) = &mut is.who else {
            return Ok(());
        };
        let learned = &mut player.learned;
        if ClassSet(learned.classes).has(class) {
            return Err(TooEarly::IsOfThatClass);
        }
        is.life.begins_again(class)?;
        learned.classes = ClassSet(learned.classes).with(class).0;
        for (highest, level) in learned.highest.iter_mut().zip(is.life.levels().0) {
            if level > 0 {
                *highest = level;
            }
        }
        learned.practices = 0;
        Ok(())
    }

    /// A tenth is left of their hit points, a fifth of their mana and half of their abilities. Only their
    /// charisma stays. Nobody goes down by it.
    pub(crate) fn is_weaker(&mut self, who: CharacterId) {
        let Some(numbers) = self.numbers_of(who) else {
            return;
        };
        let now = Numbers {
            strength: Strength {
                points: numbers.strength.points / 2,
                percent: 1,
            },
            intelligence: numbers.intelligence / 2,
            wisdom: numbers.wisdom / 2,
            dexterity: numbers.dexterity / 2,
            constitution: numbers.constitution / 2,
            most_hit_points: numbers.most_hit_points / 10,
            more_mana: numbers.more_mana / 5,
            ..numbers
        };
        self.is_seen_as(who, now);
        let Some(is) = self.characters.get_mut(who) else {
            return;
        };
        is.energy = Energy::new(is.energy.mana() / 5, is.energy.movement());
        let left = is.life.hit_points() / 10;
        self.has_hit_points(who, Living::nearest(left.into(), left));
    }
}
