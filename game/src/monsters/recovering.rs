//! Monsters that recover in a turn of their own, even while down.

use super::Procedure;
use super::abilities::Scene;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Gone};

struct Wound {
    has: i32,
    most: i32,
}

impl Wound {
    fn new(has: i32, most: i32) -> Option<Self> {
        (has < most).then_some(Self { has, most })
    }

    fn of(scene: &impl Scene, who: CharacterId) -> Result<Option<Self>, Gone> {
        let is = scene.world().character(who).ok_or(Gone)?;
        Ok(Self::new(
            is.life().hit_points(),
            scene.most(who).hit_points,
        ))
    }

    /// The fifth is applied first. Even when that is less than five
    /// the slatherer asks for five. Healing cuts it to what is missing.
    fn restores(&self) -> i32 {
        let divisor = if self.has == 0 { 1 } else { self.has };
        Self::limit(self.most / divisor, self.most / 5)
    }

    fn limit(share: i32, fifth: i32) -> i32 {
        share.min(fifth).max(5)
    }
}

/// `regenerator` in spec_mobs.c.
pub(super) fn regenerates(scene: &mut impl Scene, who: CharacterId) -> Result<Procedure, Gone> {
    let Some(wound) = Wound::of(scene, who)? else {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    };
    scene.world_mut().heal(who, wound.restores(), wound.most);
    scene.tell(who, "You regenerate.\n\r");
    scene.act(&Act::new("$n regenerates.", who).hidden(), To::Room);
    scene.world().still_there(who).map(Procedure::Everything)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn only_a_wound_heals_and_the_minimum_wins() {
        let has: i32 = kani::any();
        // Whichever signed result the division gives, one fifth comes
        // first and five points come last, even for a very small monster.
        let share: i32 = kani::any();
        let fifth: i32 = kani::any();
        let due = Wound::limit(share, fifth);
        if share < 5 || fifth < 5 {
            assert!(due == 5);
        } else if share < fifth {
            assert!(due == share);
        } else {
            assert!(due == fifth);
        }
        kani::cover!(fifth < 5 && share > 5 && due == 5, "the minimum wins");
        kani::cover!(
            share > fifth && fifth > 5 && due == fifth,
            "the limit applies"
        );

        let most: i32 = kani::any();
        kani::assume(most >= 1);
        let wound = Wound::new(has, most);
        assert!(wound.is_some() == (has < most));
        if let Some(wound) = wound {
            let ask = wound.restores();
            assert!(ask >= 5 && (ask == 5 || ask <= most / 5));
            if has == 6 && most == 100 {
                assert!(ask == 16);
            }
            if has < 0 {
                assert!(ask == 5);
            }
            if has == 0 {
                assert!(ask == (most / 5).max(5));
            }
            kani::cover!(has == -1 && ask == 5, "below zero");
            kani::cover!(has == 0 && most == 100 && ask == 20, "at zero");
            kani::cover!(has == 6 && most == 100 && ask == 16, "a full division");
            kani::cover!(
                has == 1 && most == 24 && ask == 5,
                "a fifth below the minimum"
            );
        }
        kani::cover!(has > most, "nothing is taken back");
    }
}
