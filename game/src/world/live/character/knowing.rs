//! How well somebody can do what can be learned: spells and skills. Players and monsters have it in the
//! same way, and all who ask or write it do so here.
//!
//! A player has learned it, and has it in every shape. A monster comes from its file without any. What
//! its special procedure gives it as it is made, and what it begins to know in a fight, is written with
//! [`World::takes_up`], [`World::is_given`] and [`World::gets_skill`], and a player in its shape gets
//! nothing by these.

use super::{CharacterId, Who, World};
use crate::class::Class;
use crate::effects::change::Change;
use crate::effects::numbers::skill;
use crate::save::record::Skills;
use crate::skills::{Known, Lesson, Skill};

/// One reading of what the character knows, in the body that acts.
/// The borrow ends before anything can change their gear, effects or lessons.
pub struct CurrentSkills<'a>(Option<(&'a Skills, Vec<Change>)>);

impl<'a> CurrentSkills<'a> {
    fn read(known: Option<&'a Skills>, changes: impl FnOnce() -> Vec<Change>) -> Self {
        Self(known.map(|table| (table, changes())))
    }

    /// The same percentage as [`World::skill_of`], including zero for an
    /// untaught monster even when its equipment would grant a skill.
    pub fn percent(&self, which: Skill) -> u8 {
        let Some((known, changes)) = &self.0 else {
            return 0;
        };
        let number = usize::from(which.number());
        skill(number, known.get(number).learned, changes)
    }
}

impl World {
    /// Whether they can know any spells or skills: a player, in whatever shape, and a monster that was
    /// taught one.
    pub fn can_know(&self, who: CharacterId) -> bool {
        match self.character(self.whose(who)).map(|own| &own.who) {
            Some(Who::Monster(monster)) => monster.skills != Skills::default(),
            is => is.is_some(),
        }
    }

    /// How well somebody can do this now, in percent, with all that changes it. None if they are gone.
    ///
    /// Items and effects change nothing for a monster that knows nothing at all.
    pub fn skill_of(&self, character: CharacterId, which: Skill) -> Option<u8> {
        Some(self.skills_of(character)?.percent(which))
    }

    /// Read all needed skills without walking the equipment again for each one.
    pub fn skills_of(&self, character: CharacterId) -> Option<CurrentSkills<'_>> {
        let who = self.character(character)?;
        let known = self.known_to(character)?;
        let known = self.can_know(character).then_some(known);
        Some(CurrentSkills::read(known, || {
            who.causes()
                .effects()
                .changes(&self.worn_changes(character))
        }))
    }

    /// A player or a monster has learned this so well, whatever they knew before: `learns` in handler.c.
    pub fn teach(&mut self, who: CharacterId, which: Skill, known: Known) {
        self.write_known(who, which, |_| known);
    }

    /// A player has had this lesson: it takes one of the times that they can practice, and they know the
    /// skill so well from now on.
    pub fn has_a_lesson(&mut self, who: CharacterId, which: Skill, lesson: Lesson) {
        if let Some(player) = self.player_mut(who) {
            player.learned.practices = player.learned.practices.saturating_sub(1);
            self.teach(who, which, lesson.known());
        }
    }

    /// A monster is of this class as well from now on, at its own level, and knows so well what
    /// `knows` has an answer for: `init_skills` in enginit.c. Nothing happens if it is of that class
    /// already.
    pub fn takes_up(
        &mut self,
        monster: CharacterId,
        class: Class,
        knows: impl Fn(Skill) -> Option<Known>,
    ) {
        let Some(one) = self.characters.get_mut(monster) else {
            return;
        };
        let Who::Monster(monster) = &mut one.who else {
            return;
        };
        if monster.classes.has(class) {
            return;
        }
        monster.classes = monster.classes.with(class);
        one.life.takes_up(class);
        let known = Skill::ALL
            .iter()
            .filter_map(|which| Some((*which, knows(*which)?)));
        monster.skills = with(&monster.skills, known);
    }

    /// The special procedure of a monster gives it this, whatever it knew before: `is_given` in
    /// handler.c.
    pub fn is_given(&mut self, who: CharacterId, which: Skill, known: Known) {
        self.gives(who, which, |_| known);
    }

    /// The same, but only if it did not know it before: `gets_skill` in utility.c.
    /// Whether they can use it now, including a player in its shape.
    pub fn gets_skill(&mut self, who: CharacterId, which: Skill, known: Known) -> bool {
        self.gives(who, which, |before| match before {
            Known(0) => known,
            before => before,
        });
        self.skill_of(who, which).unwrap_or_default() != 0
    }

    /// A player in the shape of a monster gets nothing from its procedure.
    fn gives(&mut self, who: CharacterId, which: Skill, new: impl FnOnce(Known) -> Known) {
        if self.character(who).is_some_and(|who| !who.is_player()) {
            self.write_known(who, which, new);
        }
    }

    /// How well they have learned it, whatever they wear and are under: `has_learned` in handler.c. Of
    /// that they learn more, and [`World::teach`] writes it. 0 if they are gone.
    pub fn learned_of(&self, who: CharacterId, which: Skill) -> Known {
        let known = self.known_to(who);
        Known(known.map_or(0, |known| known.get(which.number().into()).learned))
    }

    /// Whoever is in a shape knows what they have learned themselves.
    fn known_to(&self, who: CharacterId) -> Option<&Skills> {
        match &self.character(self.whose(who))?.who {
            Who::Player(_, player) => Some(&player.learned.skills),
            Who::Monster(monster) | Who::Shape(monster) => Some(&monster.skills),
        }
    }

    fn write_known(&mut self, who: CharacterId, which: Skill, new: impl FnOnce(Known) -> Known) {
        let own = self.whose(who);
        let skills = match self.characters.get_mut(own).map(|one| &mut one.who) {
            Some(Who::Player(_, player)) => &mut player.learned.skills,
            Some(Who::Monster(monster) | Who::Shape(monster)) => &mut monster.skills,
            None => return,
        };
        let before = Known(skills.get(usize::from(which.number())).learned);
        *skills = with(skills, [(which, new(before))].into_iter());
    }
}

/// These, but for what is known better or worse from now on.
fn with(skills: &Skills, known: impl Iterator<Item = (Skill, Known)>) -> Skills {
    let mut all: Vec<_> = (0..Skills::MOST).map(|number| skills.get(number)).collect();
    for (which, known) in known {
        if let Some(one) = all.get_mut(usize::from(which.number())) {
            one.learned = known.0;
        }
    }
    Skills::new(all)
}

#[cfg(kani)]
mod proofs {
    use super::{Change, CurrentSkills, Skill, Skills};
    use crate::save::record;

    // Two learned skills and two that only the changes can give. Reading
    // them together keeps each lesson and each change on its own skill.
    fn check(hide: Skill) {
        let taught: bool = kani::any();
        let (first, second): (u8, u8) = kani::any();
        let (step, shadow): (i64, i64) = kani::any();
        let lesson = |learned| record::Skill {
            learned,
            recognised: true,
        };
        let table = Skills::new(vec![
            record::Skill::default(),
            lesson(first),
            lesson(second),
        ]);
        let mut read = false;
        let skills = CurrentSkills::read(taught.then_some(&table), || {
            read = true;
            vec![
                Change {
                    on: 34,
                    by: step,
                    flags: 0,
                },
                Change {
                    on: 35,
                    by: shadow,
                    flags: 0,
                },
            ]
        });
        kani::cover!(
            taught && first != second && shadow > 255,
            "different lessons and a gain"
        );
        kani::cover!(taught && step < 0 && shadow > 0, "opposite changes");
        kani::cover!(
            !taught && first > 0 && shadow > 0,
            "an untaught monster gets neither"
        );
        let expected = |n| if taught { n } else { 0 };
        assert_eq!(read, taught);
        assert_eq!(skills.percent(Skill::Armor), expected(first));
        assert_eq!(
            skills.percent(Skill::Sneak),
            expected(step.clamp(0, 255) as u8)
        );
        assert_eq!(skills.percent(Skill::Teleport), expected(second));
        assert_eq!(skills.percent(hide), expected(shadow.clamp(0, 255) as u8));
        assert_eq!(skills.percent(Skill::Armor), expected(first));
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn each_skill_keeps_its_own_percentage() {
        check(Skill::Hide);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::should_panic]
    fn reading_a_neighbors_bonus_is_noticed() {
        check(Skill::Sneak);
    }
}
