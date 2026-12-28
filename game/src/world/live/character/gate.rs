//! Each end is a monster in its own right. Its turns count separately.

use super::{CharacterId, Who, World};
use crate::world::number::MonsterNumber;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct End {
    other: CharacterId,
    turns: u8,
}

/// The skill is kept in the monster's experience. Only a positive value advances the clock.
fn after(turns: u8, experience: i64, fights: bool, linked: bool) -> Option<u8> {
    let now = turns.saturating_add(u8::from(experience > 0));
    (linked && !fights && now <= 10).then_some(now)
}

impl World {
    /// Both are fresh. Nobody can join a gate to itself or to one already used, even if its other
    /// end has gone. A new monster in the same room or slot has another identity.
    pub(crate) fn join_gates(&mut self, here: CharacterId, there: CharacterId, value: u16) -> bool {
        let unused = |id| {
            matches!(self.character(id).map(|who| &who.who), Some(Who::Monster(monster))
                     if monster.entry.number() == MonsterNumber::GATE && monster.gate.is_none())
        };
        if here == there || !unused(here) || !unused(there) {
            return false;
        }
        for (one, other) in [(here, there), (there, here)] {
            if let Some(who) = self.characters.get_mut(one)
                && let Who::Monster(monster) = &mut who.who
            {
                monster.gate = Some(End { other, turns: 0 });
                who.life.is_another(who.life.levels(), i64::from(value));
            }
        }
        true
    }

    fn gate(&self, gate: CharacterId) -> Option<&End> {
        let Who::Monster(one) = &self.character(gate)?.who else {
            return None;
        };
        one.gate.as_ref()
    }

    pub(crate) fn gate_turns(&self, gate: CharacterId) -> Option<u8> {
        Some(self.gate(gate)?.turns)
    }

    pub(crate) fn other_gate(&self, gate: CharacterId) -> Option<CharacterId> {
        let other = self.gate(gate)?.other;
        self.character(other).map(|_| other)
    }

    /// The eleventh turn of either end closes both.
    pub(crate) fn gate_stays(&mut self, gate: CharacterId) -> bool {
        let linked = self.other_gate(gate).is_some();
        let fights = self.opponent(gate).is_some();
        let Some(who) = self.characters.get_mut(gate) else {
            return false;
        };
        let Who::Monster(monster) = &mut who.who else {
            return false;
        };
        let Some(end) = &mut monster.gate else {
            return false;
        };
        let Some(turns) = after(end.turns, who.life.experience(), fights, linked) else {
            return false;
        };
        end.turns = turns;
        true
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// One step for every reachable age, with any experience, and either end gone or fighting.
    /// A lasting gate at age zero stays at zero, even after the tenth turn.
    #[kani::proof]
    fn only_a_quiet_pair_lasts_ten_turns() {
        let age: u8 = kani::any();
        kani::assume(age <= 10);
        let value: i64 = kani::any();
        let fights: bool = kani::any();
        let linked: bool = kani::any();
        let next = after(age, value, fights, linked);
        kani::cover!(linked && !fights && value > 0 && age == 9 && next == Some(10));
        kani::cover!(linked && !fights && value > 0 && age == 10 && next.is_none());
        kani::cover!(linked && !fights && value == 0 && age == 0 && next == Some(0));
        kani::cover!(!linked && next.is_none());
        kani::cover!(linked && fights && next.is_none());
        if fights || !linked || (value > 0 && age == 10) {
            assert!(next.is_none());
        } else if value <= 0 {
            assert_eq!(next, Some(age));
        } else {
            assert_eq!(next, Some(age + 1));
        }
    }
}
