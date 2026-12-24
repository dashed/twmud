//! How well somebody can do what can be learned: spells and skills. Players and monsters have it in the
//! same way, and all who ask or write it do so here.
//!
//! A player has learned it, and has it in every shape. A monster comes from its file without any. What
//! its special procedure gives it as it is made, and what it begins to know in a fight, is written with
//! [`World::teach`] and [`World::gets_skill`].

use super::{CharacterId, Who, World};
use crate::effects::numbers::skill;
use crate::save::record::Skills;
use crate::skills::{Known, Skill};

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
        let who = self.character(character)?;
        let number = usize::from(which.number());
        let known = self.known_to(character)?;
        if !self.can_know(character) {
            return Some(0);
        }
        let changes = who
            .causes()
            .effects()
            .changes(&self.worn_changes(character));
        Some(skill(number, known.get(number).learned, &changes))
    }

    /// From now on they know this so well, whatever they knew before: `init_skills` in enginit.c.
    pub fn teach(&mut self, who: CharacterId, which: Skill, known: Known) {
        self.write_known(who, which, |_| known);
    }

    /// They know this so well if they did not know it before: `gets_skill` in utility.c.
    pub fn gets_skill(&mut self, who: CharacterId, which: Skill, known: Known) {
        self.write_known(who, which, |before| match before {
            Known(0) => known,
            before => before,
        });
    }

    /// A player has got better at this skill, by so many percent: what they have learned, without what is
    /// worn for it. No monster learns anything by doing it.
    pub fn improve(&mut self, who: CharacterId, which: Skill, by: u8) {
        if self.player_of(who).is_some() {
            self.write_known(who, which, |Known(before)| Known(before.saturating_add(by)));
        }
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
        let mut all: Vec<_> = (0..Skills::MOST).map(|number| skills.get(number)).collect();
        if let Some(one) = all.get_mut(usize::from(which.number())) {
            one.learned = new(Known(one.learned)).0;
        }
        *skills = Skills::new(all);
    }
}
