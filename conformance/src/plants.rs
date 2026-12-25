//! Plants grow in the land of [`telling`](crate::telling): what the C++ server does (`grow` in `drive/telling.c`),
//! and the same in the world of `game`.

use game::newcomers::{self, CannotMake};
use game::plants::{self, Garden};
use game::pulse::Heart;
use game::sounds::Sounding;
use game::world::live::ItemId;
use game::world::number::ItemNumber;

use crate::telling::{Event, Ours, Server};
use crate::world::NOW;

impl Server {
    pub fn grow(&mut self) -> Vec<Event> {
        self.events("grow")
    }
}

impl Garden for Ours<'_> {
    fn grows(&mut self, kind: ItemNumber) -> Result<ItemId, CannotMake> {
        let heart: &Heart<Sounding> = &Heart::start(NOW);
        let (world, random) = (&mut self.land.world, &mut self.random);
        newcomers::item_somewhere(kind, plants::in_the_wild, world, heart, random)
    }
}

impl Ours<'_> {
    pub fn grow(&mut self) -> Vec<Event> {
        plants::grow(self);
        self.happened()
    }
}
