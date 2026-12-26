//! Plants grow in the land of [`telling`](crate::telling): what the C++ server does (`grow` in `drive/telling.c`),
//! and the same in the world of `game`.

use game::plants::{self, Harvest};

use crate::telling::{Event, Ours, Server};

impl Server {
    pub fn grow(&mut self) -> Vec<Event> {
        self.events("grow")
    }
}

impl Ours<'_> {
    pub fn grow(&mut self) -> (Harvest, Vec<Event>) {
        let harvest = plants::in_season(self);
        (harvest, self.happened())
    }
}
