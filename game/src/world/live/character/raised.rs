//! A monster gets a level, and all that goes with it.

use super::super::money::{Outside, Purse};
use super::super::{CharacterId, World};
use super::{Energy, Who};
use crate::random::Random;
use crate::world::making::{self, GivenLevel};
use rules::life::Living;

impl World {
    /// A monster has this level from now on in each class in which it has one, and the hit points, the
    /// strength of its blows, the armor, energy, gold and worth that go with it: `generate_mob_by_level` in
    /// act.wizard.c. It has all of its hit points, and gets up if it lay there wounded.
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
        // The C++ server writes what is seen. Whatever changes it at the moment counts in that already, and
        // is taken off again when it ends.
        let (own, has) = (is.causes.own_mut(), now.numbers);
        let byte = |own: &mut i8, was: i8, now: i8| *own = own.wrapping_add(now.wrapping_sub(was));
        let word =
            |own: &mut i16, was: i16, now: i16| *own = own.wrapping_add(now.wrapping_sub(was));
        let long =
            |own: &mut i32, was: i32, now: i32| *own = own.wrapping_add(now.wrapping_sub(was));
        byte(&mut own.dice, seen.dice, has.dice);
        byte(&mut own.sides, seen.sides, has.sides);
        word(&mut own.hit_bonus, seen.hit_bonus, has.hit_bonus);
        word(&mut own.damage_bonus, seen.damage_bonus, has.damage_bonus);
        word(&mut own.more_mana, seen.more_mana, has.more_mana);
        word(
            &mut own.more_movement,
            seen.more_movement,
            has.more_movement,
        );
        word(&mut own.armor, seen.armor, has.armor);
        long(
            &mut own.most_hit_points,
            seen.most_hit_points,
            has.most_hit_points,
        );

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
