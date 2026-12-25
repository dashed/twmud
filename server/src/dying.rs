//! What a death asks of the rest of the game, as [`Play`] sees to it.

use game::fight::{Dying, Most};
use game::moment::Moment;
use game::program::OfZone;
use game::random::Random;
use game::session::Account;
use game::world::live::{Back, CharacterId, ItemId, RoomId, World};
use game::{decay, looking, presence, recovery};

use crate::missing::Part;
use crate::play::Play;

impl<P> Play<'_, P> {
    /// What the program of the zone says in which they are. 0 if there is none.
    fn zone_says(&mut self, what: OfZone, who: CharacterId) -> i64 {
        let programs = self.programs();
        let says = programs.zone(self, &mut Moment::begins(), what, who);
        says.unwrap_or(0)
    }
}

impl<P> Dying for Play<'_, P> {
    fn world_and_random(&mut self) -> (&mut World, &mut impl Random) {
        (&mut self.game.world, &mut self.game.random)
    }

    fn spares(&mut self, who: CharacterId) -> bool {
        self.zone_says(OfZone::Death, who) == 1
    }

    fn sees_to(&mut self, who: CharacterId) -> bool {
        self.zone_says(OfZone::Arena, who) != 0
    }

    /// Nothing here is kept by the body: whose connection it is, the world says.
    fn is_back(&mut self, _: &Back) {}

    fn enters_the_hall(&mut self, _: CharacterId) {
        self.is_missing(Part::Lists);
    }

    fn rent(&mut self, _: CharacterId) -> i32 {
        self.is_missing(Part::RentOfCorpses);
        0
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

    fn hears_of_it(&mut self, _: CharacterId) {
        self.is_missing(Part::Gmcp);
    }

    fn has_left(&mut self, _: CharacterId, account: Option<Account>) {
        let Some(account) = account else { return };
        if let Some(sent) = self.sessions.stop_writing(&account.name) {
            self.game.sends(sent);
        }
        presence::Scene::has_left(self, account);
    }

    fn rots(&mut self, item: ItemId, how: decay::How, hours: i32) {
        let begins = decay::begin(item, how, hours, &mut self.game.world);
        debug_assert!(begins, "a corpse that has just been made perishes once");
    }

    fn keeps_a_copy(&mut self, _: ItemId, _: Option<RoomId>) {
        self.is_missing(Part::CopiesOfCorpses);
    }
}
