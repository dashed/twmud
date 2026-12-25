//! The fight, as [`Play`] sees to it: what a blow, a round and a killing ask of the rest of the game.
//! What a death asks is in [`dying`](crate::dying).

use game::carrying::Handling;
use game::fight::{self, AtRisk, Besides, Breaks, Flees, Killing, Loot, Means, Moment};
use game::program::Handled;
use game::skills::Skill;
use game::world::flags::MonsterFlags;
use game::world::live::{CharacterId, Gone, Here, ItemId, Settled};
use game::world::number::Direction;
use game::world::template;
use game::{attacking, following, moment};

use crate::game::Game;
use crate::missing::Part;
use crate::play::Play;

impl<P> Breaks for Play<'_, P> {
    fn breaks(&mut self, _: CharacterId, _: ItemId) {
        self.is_missing(Part::Wear);
    }
}

impl<P> Flees for Play<'_, P> {
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone> {
        attacking::flees(self, who)
    }
}

impl<P> Killing for Play<'_, P> {
    fn runs(&mut self, moment: Moment, death: &Settled, killer: CharacterId) {
        let programs = self.programs();
        let begins = &mut moment::Moment::begins();
        match moment {
            Moment::Kills => programs.kill(self, begins, killer, death.who()),
            Moment::Dies => programs.old().death(self, begins, death, Some(killer)),
            Moment::DiesByScript => programs.death(self, begins, death, Some(killer)),
        }
    }

    fn is_taken_off(&mut self, item: ItemId, by: CharacterId) {
        self.handled(by, item, Handled::Removed);
    }

    fn takes_out_of(&mut self, _: CharacterId, _: Loot, _: ItemId) {
        self.is_missing(Part::Looting);
    }

    fn notes_a_killing(&mut self, _: &[u8]) {
        self.is_missing(Part::ListOfKillings);
    }
}

impl<P> fight::Scene for Play<'_, P> {
    fn texts(&self) -> &[template::Blow] {
        &self.game.texts.deeds.blows
    }

    /// Nobody can hold somebody yet: `bind` is not here.
    fn struggles_free(&mut self, _: CharacterId, _: CharacterId) -> bool {
        self.is_missing(Part::Holding);
        true
    }

    fn does(&mut self, who: CharacterId, besides: Besides, whom: CharacterId) {
        let programs = self.programs();
        let begins = &mut moment::Moment::begins();
        match besides {
            Besides::Special => {
                if self.has_flag(who, MonsterFlags::SPEC) {
                    self.is_missing(Part::SpecialProcedures);
                }
            }
            Besides::Health => programs.old().health(self, begins, who, Some(whom)),
            Besides::Program => programs.old().fight(self, begins, who, Some(whom)),
            Besides::Script => programs.fight(self, begins, who, Some(whom)),
            Besides::Items => programs.fight_of_items(self, begins, who, whom),
        }
    }

    fn stays_mounted(&mut self, _: CharacterId, _: i32) -> bool {
        self.is_missing(Part::Riding);
        true
    }

    fn rushes(&mut self, _: CharacterId, _: Direction) {
        self.is_missing(Part::Charging);
    }

    fn stops_following(&mut self, who: CharacterId) {
        following::stop(self, who);
    }

    fn wears(&mut self, who: CharacterId, with: Means, damage: i32) {
        let Game { world, random, .. } = &mut *self.game;
        let suffers = match fight::at_risk(world, random, who, with, damage) {
            Some(AtRisk::One(_)) => true,
            Some(AtRisk::All(_)) => !world.belongings(who).is_empty(),
            None => false,
        };
        if suffers {
            self.is_missing(Part::Wear);
        }
    }

    fn poisons(&mut self, _: u8, _: CharacterId, _: CharacterId) {
        self.is_missing(Part::PoisonedBlows);
    }

    fn lets_out(&mut self, _: Skill, _: CharacterId, _: CharacterId) {
        self.is_missing(Part::SpellsOfWeapons);
    }
}
