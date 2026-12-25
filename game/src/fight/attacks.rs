//! How many blows somebody has in a turn: `get_attack_count` in fight.c.

use rules::blows::{Pace, blows_of_a_monster, blows_of_a_player};

use crate::random::Random;

/// All that it depends on.
#[derive(Clone, Copy, Debug)]
pub struct Attacks {
    pub fighter: Fighter,
    /// For this turn only.
    pub bonus: i16,
    pub is_hasty: bool,
    pub is_slow: bool,
    /// Of whoever has the limbs of a beast now.
    pub limbs: Option<Limbs>,
}

#[derive(Clone, Copy, Debug)]
pub enum Fighter {
    /// With as many as its file says.
    Monster(i16),
    /// A player in the shape of a monster has those of the shape.
    Shape(i16),
    /// One, and one more for each of the eleven skills that helps: so well they have learned these.
    Player([u8; 11]),
}

#[derive(Clone, Copy, Debug)]
pub struct Limbs {
    pub learned: u8,
    /// As a shifter.
    pub level: u8,
}

impl Attacks {
    /// Those of this turn. Only players draw for theirs.
    pub fn drawn(&self, random: &mut impl Random) -> i32 {
        if let Fighter::Monster(own) = self.fighter {
            return blows_of_a_monster(own, self.bonus);
        }
        let mut helps = |learned: u8| random.number(1, 101) < learned.into();
        let mut bonus = i32::from(self.bonus);
        if let Some(limbs) = self.limbs {
            for (level, part) in [(0, 1), (50, 2), (100, 3)] {
                if limbs.level >= level && helps(limbs.learned / part) {
                    bonus += 1;
                }
            }
        }
        let own = match self.fighter {
            Fighter::Monster(own) | Fighter::Shape(own) => own.into(),
            Fighter::Player(melee) => {
                let more = melee.into_iter().filter(|learned| helps(*learned));
                1 + more.count() as i32
            }
        };
        let pace = Pace {
            bonus,
            hasty: self.is_hasty,
            slow: self.is_slow,
        };
        blows_of_a_player(own, pace)
    }
}
