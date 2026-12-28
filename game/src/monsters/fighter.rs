//! The moves of a fighter in utility.c. What it learns stays with the
//! monster. Whoever fights in its shape has their own training.

use crate::random::Random;
use crate::skills::feats;
use crate::skills::{Known, Played, Skill};
use crate::slot::Slot;
use crate::world::flags::MonsterFlags;

/// What `FighterMove` picks, and what it teaches the first time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Berserk,
    Bash,
    Disarm,
    Kick,
}

impl Move {
    pub const ALL: [Move; 4] = [Self::Berserk, Self::Bash, Self::Disarm, Self::Kick];

    fn drawn(roll: i32) -> Self {
        match roll {
            1 => Self::Berserk,
            2 => Self::Bash,
            3 => Self::Disarm,
            _ => Self::Kick,
        }
    }

    pub const fn teaches(self) -> Skill {
        match self {
            Self::Berserk => Skill::Berserk,
            Self::Bash => Skill::Bash,
            Self::Disarm => Skill::Disarm,
            Self::Kick => Skill::Kick,
        }
    }

    /// How well a monster learns it, before the usual limit.
    pub fn percent(self, level: u8, armed: bool) -> i32 {
        let begins = if self == Self::Disarm && !armed {
            60
        } else {
            10
        };
        begins + 4 * i32::from(level)
    }

    const fn tries(self) -> Skill {
        // The server calls do_bash with command zero here. That is
        // trip, even though what the fighter just learned is bash.
        match self {
            Self::Bash => Skill::Trip,
            _ => self.teaches(),
        }
    }
}

// Check the command it tries, including trip when it learned bash.
const _: () = {
    let mut i = 0;
    while i < Move::ALL.len() {
        assert!(feats::feat(Move::ALL[i].tries()).is_some());
        i += 1;
    }
};

pub(super) fn fights(scene: &mut impl Played) {
    let who = scene.player();
    let world = scene.world();
    let Some(enemy) = world.opponent(who) else {
        return;
    };
    let timid = world
        .character(who)
        .is_some_and(|is| is.traits().flags.has(MonsterFlags::WIMPY));
    let choice = Move::drawn(scene.random().number(1, 4));
    if choice == Move::Berserk && timid && scene.random().number(1, 15) != 5 {
        return;
    }
    let world = scene.world();
    let armed = world.worn(who, Slot::Wielded).is_some();
    let known = Known::percent(choice.percent(world.level_of(who), armed));
    let taught = choice.teaches();
    if !scene.world_mut().gets_skill(who, taught, known) {
        return;
    }
    let tried = if choice == Move::Berserk {
        feats::uses(scene, choice.tries(), b"")
    } else {
        feats::by_description(scene, choice.tries(), enemy)
    };
    debug_assert!(tried.is_ok(), "every move has a feat");
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn every_move_teaches_its_skill_up_to_the_limit() {
        let level: u8 = kani::any();
        let armed: bool = kani::any();
        let roll: i32 = kani::any();
        kani::assume((1..=4).contains(&roll));
        let choice = Move::drawn(roll);
        let percent = Known::percent(choice.percent(level, armed)).0;
        let start = if roll == 3 && !armed { 60u16 } else { 10u16 };
        assert!(u16::from(percent) == (start + (u16::from(level) << 2)).min(255));
        assert!(
            choice.tries()
                == match roll {
                    1 => Skill::Berserk,
                    2 => Skill::Trip,
                    3 => Skill::Disarm,
                    _ => Skill::Kick,
                }
        );
        assert!(
            choice.teaches()
                == if roll == 2 {
                    Skill::Bash
                } else {
                    choice.tries()
                }
        );
        kani::cover!(roll == 2 && percent == 254, "bash at level 61");
        kani::cover!(
            roll == 2 && level == 62 && percent == 255,
            "bash at level 62"
        );
        kani::cover!(
            roll == 3 && !armed && level == 48 && percent == 252,
            "no weapon at level 48"
        );
        kani::cover!(
            roll == 3 && !armed && level == 49 && percent == 255,
            "no weapon at level 49"
        );
    }
}
