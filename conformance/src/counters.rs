//! The pawnshop, the morgue and the dump in a small land: what the C++ server does (`drive/counters.h`), and
//! the same in the world of `game`.

use game::behind::{self, Sells};
use game::commands::CommandNumber;
use game::sight::View;
use game::{dump, pawnshop};

use crate::commands::hex;
use crate::telling::{Event, Ours, Server};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    Pawnshop,
    /// The corpses are in the next room.
    Morgue,
    Dump,
    Mender(usize),
}

/// Somebody types the command with this number, and this behind it, where this counter is.
#[derive(Clone, Debug)]
pub struct Visit {
    pub counter: Counter,
    pub who: usize,
    pub command: u16,
    pub argument: String,
}

impl Server {
    /// What happens, and whether the counter took it.
    pub fn visits(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let owner;
        let counter = match visit.counter {
            Counter::Mender(mender) => {
                owner = format!("repair {mender}");
                owner.as_str()
            }
            Counter::Pawnshop => "pawnshop",
            Counter::Morgue => "morgue",
            Counter::Dump => "dump",
        };
        let (who, command) = (visit.who, visit.command);
        let argument = hex(visit.argument.as_bytes());
        let events = self.events(&format!("visits {counter} {who} {command} {argument}"));
        (events, self.0.ask("dealt") == "1")
    }

    /// What each thing would cost in the morgue.
    pub fn prices(&mut self) -> Vec<i32> {
        serde_json::from_str(&self.0.ask("prices")).expect("a number for each")
    }
}

impl Ours<'_> {
    pub fn visits(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let command = CommandNumber(visit.command);
        let argument = visit.argument.as_bytes();
        let took = match visit.counter {
            Counter::Mender(index) => {
                let mender = self.land.characters[index];
                game::monsters::mending::command(self, mender, who, command, argument)
            }
            Counter::Pawnshop => pawnshop::command(self, who, command, argument),
            Counter::Morgue => behind::command(self, Sells::Corpses, who, command, argument),
            Counter::Dump => dump::command(self, who, command, argument),
        };
        (self.happened(), took)
    }

    pub fn prices(&self) -> Vec<i32> {
        let price = |item| self.world().item(item).expect("it is there").values[3];
        self.land.items.iter().copied().map(price).collect()
    }
}
