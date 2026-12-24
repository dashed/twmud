//! Gold in hand and in the bank. Only here is it written.
//!
//! This is only the frame for the rules of who pays whom, which are not here yet.

use super::{CharacterId, World};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Money {
    in_hand: i32,
    in_bank: i32,
}

impl Money {
    pub fn new(in_hand: i32, in_bank: i32) -> Money {
        Money { in_hand, in_bank }
    }

    pub fn in_hand(&self) -> i32 {
        self.in_hand
    }

    pub fn in_bank(&self) -> i32 {
        self.in_bank
    }
}

impl World {
    /// Takes whatever it is given. TODO(#17): the rules of who pays whom take its place, and nothing
    /// else may use it before. False if they are gone.
    pub fn set_money(&mut self, who: CharacterId, money: Money) -> bool {
        let who = self.characters.get_mut(who);
        who.map(|who| who.money = money).is_some()
    }

    /// What they have in hand goes along into another body, whatever that had. The bank knows only
    /// their own.
    pub(in super::super) fn gold_goes_along(&mut self, from: CharacterId, to: CharacterId) {
        let from = self.characters.get_mut(from);
        let gold = from.map(|from| std::mem::take(&mut from.money.in_hand));
        if let (Some(gold), Some(to)) = (gold, self.characters.get_mut(to)) {
            to.money.in_hand = gold;
        }
    }
}
