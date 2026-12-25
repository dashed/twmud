//! The fight, as [`Play`] sees to it: what a blow, a death and a killing ask of the rest of the game.

use game::fight::{self, Besides, Breaks, Dying, Flees, Killing, Loot, Means, Moment, Most};
use game::looking;
use game::random::Random;
use game::skills::Skill;
use game::world::flags::{Immunities, MonsterFlags};
use game::world::live::{
    Back, Character, CharacterId, Gone, Here, ItemId, Kind, RoomId, Settled, World,
};
use game::world::number::Direction;
use game::world::template::{self, Trigger};
use game::{attacking, decay, following, presence, recovery};

use crate::missing::Part;
use crate::play::Play;

impl<P> Play<'_, P> {
    /// The program of an item that somebody has.
    fn has_item_program(&self, item: ItemId) -> bool {
        let world = &self.game.world;
        let kind = world.item(item).map(|item| item.number());
        kind.is_some_and(|kind| world.programs().items.contains_key(&kind))
    }

    /// Whether a monster has a program of the newer kind, for whatever it is.
    fn has_script(&self, who: CharacterId) -> bool {
        let world = &self.game.world;
        match world.character(who).map(|is| is.kind()) {
            Some(Kind::Monster(kind)) => world.programs().monsters.contains_key(&kind),
            _ => false,
        }
    }

    fn has_zone_program(&self, who: CharacterId) -> bool {
        let world = &self.game.world;
        let room = world.room_of(who).and_then(|room| world.room(room));
        room.is_some_and(|room| world.programs().zones.contains_key(&room.zone))
    }
}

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

impl<P> Dying for Play<'_, P> {
    fn world_and_random(&mut self) -> (&mut World, &mut impl Random) {
        (&mut self.game.world, &mut self.game.random)
    }

    fn spares(&mut self, who: CharacterId) -> bool {
        if self.has_zone_program(who) {
            self.is_missing(Part::ZonePrograms);
        }
        false
    }

    fn sees_to(&mut self, who: CharacterId) -> bool {
        if self.has_zone_program(who) {
            self.is_missing(Part::ZonePrograms);
        }
        false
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

    fn saves(&mut self, who: CharacterId) {
        presence::saves(self, who, false);
    }

    fn hears_of_it(&mut self, _: CharacterId) {
        self.is_missing(Part::Gmcp);
    }

    fn saves_the_dead(&mut self, who: CharacterId) -> bool {
        presence::is_kept(self, who)
    }

    /// Their file has all that is theirs by now, and nobody has changed it since. So it says who is at
    /// the menu, as in the server, which reads it again.
    fn has_left(&mut self, _: CharacterId, was: Character) {
        let Some(name) = was.login().map(|login| login.name().clone()) else {
            return;
        };
        if let Some(sent) = self.sessions.stop_writing(&name) {
            self.game.sends(sent);
        }
        if let Some(account) = self.game.account_of(&name) {
            presence::Scene::has_left(self, account);
        }
    }

    fn rots(&mut self, item: ItemId, how: decay::How, hours: i32) {
        let game = &mut *self.game;
        let begins = decay::begin(item, how, hours, &mut game.world, &mut game.heart);
        debug_assert!(begins, "a corpse that has just been made perishes once");
    }

    fn keeps_a_copy(&mut self, _: ItemId, _: Option<RoomId>) {
        self.is_missing(Part::CopiesOfCorpses);
    }
}

impl<P> Killing for Play<'_, P> {
    fn runs(&mut self, moment: Moment, death: &Settled, killer: CharacterId) {
        let has = match moment {
            Moment::Kills => self.has_script(killer),
            Moment::Dies => self.game.has_program(death.who(), &[Trigger::Death]),
            Moment::DiesByScript => self.has_script(death.who()),
        };
        if has {
            self.is_missing(Part::MonsterPrograms);
        }
    }

    fn is_taken_off(&mut self, item: ItemId, _: CharacterId) {
        if self.has_item_program(item) {
            self.is_missing(Part::ItemPrograms);
        }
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

    fn struggles_free(&mut self, who: CharacterId, captor: CharacterId) -> bool {
        let world = &self.game.world;
        let safety = world.safety(who, captor, Skill::Bind, 0, Immunities::HOLD);
        safety.holds(&mut self.game.random)
    }

    fn does(&mut self, who: CharacterId, besides: Besides, _: CharacterId) {
        let world = &self.game.world;
        let missing = match besides {
            Besides::Special => self
                .has_flag(who, MonsterFlags::SPEC)
                .then_some(Part::SpecialProcedures),
            Besides::Health => self
                .game
                .has_program(who, &[Trigger::Health])
                .then_some(Part::MonsterPrograms),
            Besides::Program => self
                .game
                .has_program(who, &[Trigger::Fight])
                .then_some(Part::MonsterPrograms),
            Besides::Script => self.has_script(who).then_some(Part::MonsterPrograms),
            Besides::Items => world
                .belongings(who)
                .into_iter()
                .any(|item| self.has_item_program(item))
                .then_some(Part::ItemPrograms),
        };
        if let Some(part) = missing {
            self.is_missing(part);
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

    fn wears(&mut self, _: CharacterId, _: Means, _: i32) {
        self.is_missing(Part::Wear);
    }

    fn poisons(&mut self, _: u8, _: CharacterId, _: CharacterId) {
        self.is_missing(Part::PoisonedBlows);
    }

    fn lets_out(&mut self, _: Skill, _: CharacterId, _: CharacterId) {
        self.is_missing(Part::SpellsOfWeapons);
    }
}
