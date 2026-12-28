//! The fight, as [`Play`] sees to it: what a blow, a round and a killing ask of the rest of the game.
//! What a death asks is in [`dying`](crate::dying).

use game::actions::{Action, FileLog};
use game::carrying::{self, Handling};
use game::fight::{self, Besides, Breaks, Flees, Killing, Loot, Means, Moment};
use game::moment::WhileDying;
use game::monsters::{Scene, procedures};
use game::program::Handled;
use game::scraps::{self, Harm};
use game::spells::{self, LetsOut, Unleashed};
use game::telling::{Act, Telling, To};
use game::world::live::{CharacterId, Gone, Here, ItemId};
use game::world::number::Direction;
use game::world::template;
use game::{attacking, following, moment, movement};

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
    fn act_during(&mut self, during: &WhileDying<'_>, act: &Act<'_>, to: To) {
        self.during_death(during).act(act, to);
    }

    fn runs(&mut self, moment: Moment, during: &WhileDying<'_>, killer: CharacterId) {
        let death = during.death;
        let programs = self.programs();
        let begins = &mut moment::Moment::begins();
        match moment {
            Moment::Kills => programs.kill(self, begins, killer, death.who()),
            Moment::Dies => {
                let mut play = self.death_program(during);
                programs.old().death(&mut play, begins, death, Some(killer))
            }
            Moment::DiesByScript => {
                let mut play = self.death_program(during);
                programs.death(&mut play, begins, death, Some(killer))
            }
        }
    }

    fn is_taken_off(&mut self, item: ItemId, during: &WhileDying<'_>) {
        let by = during.death.who();
        self.during_death(during)
            .handled(by, item, Handled::Removed);
    }

    fn takes_out_of(&mut self, who: CharacterId, what: Loot, remains: ItemId) {
        carrying::loots(self, who, what, remains);
    }

    fn notes_a_killing(&mut self, text: &[u8]) {
        self.file_log(Action::Killed(text));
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
                if procedures::asked(&self.game.world, who) {
                    let _ = self.procedure(who);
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
