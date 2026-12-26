//! The fight, as [`Play`] sees to it: what a blow, a round and a killing ask of the rest of the game.
//! What a death asks is in [`dying`](crate::dying).

use game::carrying::{self, Handling};
use game::fight::{self, Besides, Breaks, Flees, Killing, Loot, Means, Moment};
use game::monsters::procedures::{self, Compiled};
use game::program::Handled;
use game::scraps::{self, Harm};
use game::spells::{self, LetsOut, Unleashed};
use game::world::flags::MonsterFlags;
use game::world::live::{CharacterId, Gone, Here, ItemId, Settled};
use game::world::number::Direction;
use game::world::template;
use game::{attacking, following, moment, movement};

use crate::missing::Part;
use crate::play::Play;

impl<P> Breaks for Play<'_, P> {
    fn breaks(&mut self, who: CharacterId, item: ItemId) {
        scraps::breaks(self, who, item, Harm::Blow);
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

    fn takes_out_of(&mut self, who: CharacterId, what: Loot, remains: ItemId) {
        carrying::loots(self, who, what, remains);
    }

    fn notes_a_killing(&mut self, _: &[u8]) {
        self.is_missing(Part::ListOfKillings);
    }
}

impl<P> fight::Scene for Play<'_, P> {
    fn texts(&self) -> &[template::Blow] {
        &self.game.texts.deeds.blows
    }

    fn does(&mut self, who: CharacterId, besides: Besides, whom: CharacterId) {
        let programs = self.programs();
        let begins = &mut moment::Moment::begins();
        match besides {
            Besides::Special => {
                if self.has_flag(who, MonsterFlags::SPEC) {
                    match procedures::of(&self.game.world, who) {
                        Some(Compiled::BreathWeapon) => {
                            let _ = procedures::breath_weapon(self, who);
                        }
                        _ => self.is_missing(Part::SpecialProcedures),
                    }
                }
            }
            Besides::Health => programs.old().health(self, begins, who, Some(whom)),
            Besides::Program => programs.old().fight(self, begins, who, Some(whom)),
            Besides::Script => programs.fight(self, begins, who, Some(whom)),
            Besides::Items => programs.fight_of_items(self, begins, who, whom),
        }
    }

    fn rushes(&mut self, who: CharacterId, way: Direction) {
        movement::rushes(self, who, way);
    }

    fn stops_following(&mut self, who: CharacterId) {
        following::stop(self, who);
    }

    fn wears(&mut self, who: CharacterId, with: Means, damage: i32) {
        scraps::falls_on(self, who, with, damage);
    }

    fn poisons(&mut self, level: u8, by: CharacterId, who: CharacterId) {
        let classes = self.game.world.classes_of(by).unwrap_or_default();
        spells::poison(self, level, classes, who);
    }
}

impl<P> LetsOut for Play<'_, P> {
    fn lets_out(&mut self, spell: Unleashed) {
        spell.goes_off(self);
    }
}
