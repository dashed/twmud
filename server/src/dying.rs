//! What a death asks of the rest of the game, as [`Play`] sees to it.

use game::fight::{Dying, Most};
use game::moment::WhileDying;
use game::program::OfZone;
use game::session::Account;
use game::world::live::{CharacterId, ItemId, RoomId};
use game::{decay, looking, presence, recovery};

use crate::play::Play;

impl<P> Dying for Play<'_, P> {
    fn parts_during(&mut self, body: CharacterId, during: &WhileDying<'_>) {
        game::following::part(&mut self.during_death(during), body);
    }

    fn spares(&mut self, during: &WhileDying<'_>) -> bool {
        self.during_death(during)
            .zone_says(OfZone::Death, during.death.who())
            == 1
    }

    fn sees_to(&mut self, who: CharacterId) -> bool {
        self.zone_says(OfZone::Arena, who) != 0
    }

    fn looks(&mut self, who: CharacterId) {
        looking::look(self, who, b"");
    }

    fn most(&self, who: CharacterId) -> Most {
        let body = recovery::body(self, who, self.game.heart.now());
        body.map_or_else(Most::default, |body| Most {
            hit_points: body.most_hit_points(),
            mana: body.most_mana(),
            movement: body.most_movement(),
        })
    }

    fn hears_of_it(&mut self, who: CharacterId) {
        self.announces_death(who);
    }

    fn has_left(&mut self, _: CharacterId, account: Option<Account>) {
        let Some(account) = account else { return };
        presence::Scene::has_left(self, account);
    }

    fn rots(&mut self, item: ItemId, origin: decay::Origin, hours: i32) {
        let begins = decay::begin(item, origin, hours, &mut self.game.world);
        debug_assert!(begins, "a corpse that has just been made perishes once");
    }

    fn keeps_a_copy(&mut self, who: CharacterId, corpse: ItemId, died_in: Option<RoomId>) {
        self.keeps_the_corpse(who, corpse, died_in);
    }
}
