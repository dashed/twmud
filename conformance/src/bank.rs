//! The bank in a small land: what the C++ server does (`drive/bank.h`), and the same in the world of
//! `game`.

use game::bank;
use game::commands::CommandNumber;
use game::sight::View;
use game::telling::Telling;
use game::world::live::CharacterId;
use game::world::live::money::Purse;

use crate::commands::hex;
use crate::telling::{Event, Ours, Server};

/// Somebody types the command with this number, and this behind it, in the bank.
#[derive(Clone, Debug)]
pub struct Visit {
    pub who: usize,
    pub command: u16,
    pub argument: String,
}

/// In hand, and in the bank.
pub type Purses = [i64; 2];

impl Server {
    /// This god reads from here on what the log says.
    pub fn hears(&mut self, god: usize) {
        self.0.tell(&format!("hears {god}"));
    }

    /// What happens, and whether the bank took it.
    pub fn banks(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let Visit {
            who,
            command,
            argument,
        } = visit;
        let argument = hex(argument.as_bytes());
        let events = self.events(&format!("banks {who} {command} {argument}"));
        (events, self.0.ask("served") == "1")
    }

    /// What each of the characters has.
    pub fn purses(&mut self) -> Vec<Purses> {
        serde_json::from_str(&self.0.ask("purses")).expect("two numbers for each")
    }
}

/// The hunters are for whoever ports `launch_hunter`. It sends none for a level above 50. For the
/// others it finds no hall of the guard in a land, and the log says so: `Ours::hears`.
impl bank::Scene for Ours<'_> {
    fn sends_a_hunter(&mut self, level: u8) {
        if let Some(god) = self.hears.filter(|_| level <= 50) {
            let god = self.land.characters[god];
            self.tell(god, b"[No guard hall for bounty hunters]\n\r");
        }
    }

    fn saves(&mut self, who: CharacterId) {
        self.was_saved(who, true);
    }
}

impl Ours<'_> {
    pub(crate) fn was_saved(&mut self, who: CharacterId, here: bool) {
        let who = self.land.characters.iter().position(|one| *one == who);
        let who = who.expect("they are there");
        self.events.push(Event::Saved(who, here));
    }

    pub fn banks(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let command = CommandNumber(visit.command);
        let took = bank::command(self, who, command, visit.argument.as_bytes());
        (self.happened(), took)
    }

    pub fn purses(&self) -> Vec<Purses> {
        let has = |purse| self.world().gold_in(purse).unwrap_or_default();
        let of = |who: &CharacterId| [Purse::Hand(*who), Purse::Bank(*who)].map(has);
        self.land.characters.iter().map(of).collect()
    }
}
