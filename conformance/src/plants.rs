//! Plants grow in the land of [`telling`](crate::telling): what the C++ server does (`grow` in `drive/telling.c`),
//! and the same in the world of `game`.

use game::newcomers::CannotMake;
use game::plants::{self, Grown};
use game::pulse::Heart;
use game::sounds::Sounding;
use game::telling::Telling;
use game::world::number::ItemNumber;

use crate::telling::{Event, Ours, Server};
use crate::world::NOW;

impl Server {
    pub fn grow(&mut self) -> Vec<Event> {
        self.events("grow")
    }
}

/// What has grown, and of what cannot, why.
pub type Harvest = Vec<Result<Grown, (ItemNumber, CannotMake)>>;

impl Ours<'_> {
    pub fn grow(&mut self) -> (Harvest, Vec<Event>) {
        let heart: &Heart<Sounding> = &Heart::start(NOW);
        let harvest = plants::grow(&mut self.land.world, heart, &mut self.random);
        for grown in harvest.iter().flatten() {
            self.tell_room(grown.room, &grown.line(), &[]);
        }
        (harvest, self.happened())
    }
}
