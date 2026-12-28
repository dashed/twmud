//! A monster gets a level, and all that goes with it.

use super::super::money::{Outside, Purse};
use super::super::{CharacterId, World};
use super::{Energy, Who};
use crate::random::Random;
use crate::world::making::{self, GivenLevel};
use rules::life::Living;

impl World {
    /// A monster keeps its bard level. It gets this level in every other class in which it has one,
    /// together with the hit points, strength of its blows, armor, energy, gold and worth that go with
    /// the change. See generate_mob_by_level in act.wizard.c. Its wounds heal and it gets up.
    ///
    /// False, and nothing changes, for who is gone, and for players in whatever shape.
    pub fn gets_level(
        &mut self,
        monster: CharacterId,
        level: GivenLevel,
        random: &mut impl Random,
    ) -> bool {
        let Some(seen) = self.numbers_of(monster) else {
            return false;
        };
        let is = self.characters.get_mut(monster);
        let Some(is) = is.filter(|is| matches!(is.who, Who::Monster(_))) else {
            return false;
        };
        let was = (is.life.levels(), seen, is.traits.attacks);
        let now = making::raised(was, level, random);
        is.life.is_another(now.levels, now.experience);
        is.traits.attacks = now.attacks;
        is.energy = Energy::new(now.energy, now.energy);
        let has = now.numbers;
        self.is_seen_as(monster, has);

        let all = Living::nearest(has.most_hit_points.into(), has.most_hit_points);
        // Whoever is just dying does not come back by it.
        let _ = self.has_hit_points(monster, all);

        let (hand, new) = (Purse::Hand(monster), Purse::Outside(Outside::New));
        let had = self.gold_in(hand).unwrap_or_default() as u32;
        let paid = self.pay(hand, new, had);
        let paid = paid.and_then(|()| self.pay(new, hand, now.gold));
        debug_assert_eq!(paid, Ok(()), "an empty purse has room for it");
        true
    }
}
