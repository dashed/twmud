//! What an eye tyrant borrows for its blast in spec_mobs.c.
//! Its class, level and mana are in effect during the ordinary
//! skill and everything it calls, even if the skill fails.

use super::super::{CharacterId, Energy, Life, Who, World};
use super::Skills;
use crate::class::{Class, ClassSet};
use crate::skills::{Known, Skill};

const PSI: Class = Class::Psionicist;

struct Loan {
    mana: i16,
    new_class: bool,
}

impl Loan {
    fn begins(
        had: bool,
        classes: &mut ClassSet,
        skills: &mut Option<Skills>,
        life: &mut Life,
        energy: &mut Energy,
    ) -> Self {
        // A god can have set the class without a lesson. SpaceForSkills
        // precedes the class check and outlasts the loan.
        skills.get_or_insert_default();
        if !had {
            *classes = classes.with(PSI);
            life.takes_up(PSI);
        }
        Self {
            mana: energy.exchanges_mana(25),
            new_class: !had,
        }
    }

    fn ends(self, classes: &mut ClassSet, life: &mut Life, energy: &mut Energy) {
        energy.exchanges_mana(self.mana);
        if self.new_class {
            classes.0 &= !ClassSet::of(PSI).0;
            let mut levels = life.levels();
            levels.0[PSI as usize] = 0;
            life.is_another(levels, life.experience());
        }
    }
}

#[must_use = "give back what was borrowed after the blast"]
pub(crate) struct Borrowed {
    who: CharacterId,
    loan: Loan,
}

impl World {
    /// A player in its shape keeps their own skills. A psionicist
    /// keeps its own level and spells, even if it never learned blast.
    pub(crate) fn for_blast(&mut self, who: CharacterId) -> Option<Borrowed> {
        let had = self.has_class(who, PSI);
        let one = self.characters.get_mut(who)?;
        let (Who::Monster(monster) | Who::Shape(monster)) = &mut one.who else {
            return None;
        };
        let loan = Loan::begins(
            had,
            &mut monster.classes,
            &mut monster.skills,
            &mut one.life,
            &mut one.energy,
        );
        if loan.new_class {
            self.is_given(who, Skill::Blast, Known(101));
        }
        Some(Borrowed { who, loan })
    }
}

impl Borrowed {
    /// A blast can end a life. Only the same body can give anything back.
    pub(crate) fn gives_back(self, world: &mut World) {
        let Some(one) = world.characters.get_mut(self.who) else {
            return;
        };
        let (Who::Monster(monster) | Who::Shape(monster)) = &mut one.who else {
            return;
        };
        let forgets = self.loan.new_class;
        self.loan
            .ends(&mut monster.classes, &mut one.life, &mut one.energy);
        if forgets {
            world.is_given(self.who, Skill::Blast, Known(0));
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::class::Levels;
    use rules::position::Position;

    /// A shape can have its player's class even if its own set is empty.
    /// The blast can change experience and movement on the way.
    #[kani::proof]
    #[kani::unwind(15)]
    fn gives_back_only_the_loan() {
        let before = ClassSet(kani::any());
        let mut classes = before;
        let had = before.has(PSI) || kani::any();
        let levels = Levels(kani::any());
        let mut life = Life::new(1, Position::Standing.into(), kani::any(), levels);
        let highest = life.level();
        let mana = kani::any();
        let mut energy = Energy::new(mana, kani::any());
        let start = energy;
        let mut skills = None;
        let loan = Loan::begins(had, &mut classes, &mut skills, &mut life, &mut energy);
        assert!(skills.is_some());
        let mut want = levels;
        if !had {
            want.0[PSI as usize] = highest;
        }
        assert!(loan.new_class == !had);
        assert!(classes == if had { before } else { before.with(PSI) });
        assert!(life.levels() == want);
        assert!(energy.mana() == 25 && energy.movement() == start.movement());
        let experience = kani::any();
        life.is_another(life.levels(), experience);
        let movement = kani::any();
        energy = Energy::new(kani::any(), movement);
        loan.ends(&mut classes, &mut life, &mut energy);
        if !had {
            want.0[PSI as usize] = 0;
        }
        assert!(life.experience() == experience && life.levels() == want);
        assert!(classes == before);
        assert!(energy.mana() == mana && energy.movement() == movement);
        kani::cover!(had && before.has(PSI), "a psionicist");
        kani::cover!(
            before.has(PSI) && levels.0[PSI as usize] == 0 && skills.is_some(),
            "a class without a lesson"
        );
        kani::cover!(had && !before.has(PSI), "the player's class");
        kani::cover!(
            !had && highest == 120 && mana < 0,
            "an eye tyrant already in debt"
        );
        kani::cover!(
            !had && levels.0[PSI as usize] != 0,
            "a level without the class"
        );
    }
}
