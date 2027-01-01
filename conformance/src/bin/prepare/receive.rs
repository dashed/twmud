//! An unsaved pickup followed by an ordinary mail collection. Supply a
//! small world and a clock, leaving both saves to the production store.

use std::path::Path;

use conformance::arrivals::arrival;
use conformance::corpse::Ours;
use conformance::world::{NOW, parts};
use game::calendar::{Clock, UnixTime};
use game::channels::log::LogLine;
use game::last_corpse;
use game::mail::{self, Letters, Mailing};
use game::newcomers::{Making, Parts};
use game::player::saving::Saving;
use game::player::{self, ToWrite, away};
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::save::{FileName, InFile, Installed};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::live::{CharacterId, Place, RoomId, World};
use rules::install::collection::Owner;
use server::files::Files;

pub(super) fn receive(root: &Path) {
    let _lock = tw::runtime::DirLock::acquire(root).unwrap();
    let mut game = Collect {
        world: Ours::default().world,
        files: Files::of(&root.join("lib")),
        random: Generators::at(NOW),
    };
    let name = FileName::of(b"propann").unwrap();
    let mut store = game.files.of_players(NOW);
    let bytes = away::open_player(&mut game.world, &mut store, &name)
        .unwrap()
        .unwrap();
    let save = game::save::read(&bytes).unwrap().exact().unwrap();
    let mut parts = parts(&mut game.world, &mut game.random);
    let who = player::enter(&mut parts, arrival(name.as_bytes()), save).who;
    let corpse = last_corpse::comes_back(&mut store, &mut parts, &mut Vec::new())
        .unwrap()
        .unwrap();
    let ring = game
        .world
        .items_in(Place::Inside(corpse))
        .find(|&it| game.world.item(it).unwrap().short_description.as_bytes() == b"a ring")
        .unwrap();
    game.world.put(ring, Place::Carried(who)).unwrap();
    last_corpse::settle_soon(&mut game.world, &mut store);
    mail::receives(&mut game, who);
    assert_eq!(game.world.carried_count(who), 2);
    assert!(!game.files.skips_save(who));
    assert_eq!(game.files.reserved_player(), None);
    super::mark("received");
}

struct Collect {
    world: World,
    files: Files,
    random: Generators,
}

impl Mailing for Collect {
    fn letters(&mut self) -> impl Letters {
        self.files.of_players(NOW)
    }

    fn hands_out_mail(&mut self, request: mail::Collection) -> mail::Delivery {
        let who = request.owner(&self.world);
        assert!(self.files.starts_collection(who, &request));
        assert_eq!(self.files.reserved_player(), Some(who));
        let receipt = request.save(self);
        assert!(receipt.installed().is_some());
        assert!(self.files.skips_save(who));
        let (owner, warning) = self
            .files
            .ends_collection(receipt, &mut self.world, NOW)
            .unwrap();
        assert_eq!(owner, Owner::Transferred);
        assert!(warning.is_none());
        mail::Delivery::HandedOver
    }
}

impl Saving for Collect {
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        Ok(save
            .install(&mut self.world, &mut self.files.of_players(NOW))
            .unwrap())
    }
}

impl Making for Collect {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.world, &mut self.random)
    }
}

impl Chances for Collect {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Clock for Collect {
    fn now(&self) -> UnixTime {
        NOW
    }
}

impl Stage for Collect {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl View for Collect {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Collect {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Away
    }
    fn playing(&self) -> Vec<CharacterId> {
        Vec::new()
    }
    fn send(&mut self, _: CharacterId, _: &[u8]) {}
    fn watches(&self, _: CharacterId) -> bool {
        false
    }
    fn noticed(&mut self, _: CharacterId, _: Noticed) {}
    fn keep(&mut self, _: LogLine<'_>) {}
}

impl game::player::readings::Reports for Collect {
    fn records(&self, _: game::player::readings::Entry<'_>) {}
}
