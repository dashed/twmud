//! The guilds in a small land: what the C++ server does (`drive/guildhall.h`).

use std::path::Path;

use game::world::text::Text;

use crate::bank::Visit;
use crate::commands::{hex, unhex};
use crate::telling::{Event, Server};

/// One of them: its `GUILD_*`, name, description, gold and experience.
pub type About = (i32, Text, Text, i64, i64);

/// The guilds from 1 on, and of each character the number and the flags that their save would have, and
/// their experience.
pub type State = (Vec<About>, Vec<(i32, i32, i64)>);

/// The two files.
pub const FILES: [&str; 2] = ["guilds.dat", "guilds.log"];

impl Server {
    /// The game has guilds from here on: those of the files in this directory.
    pub fn opens_guilds(&mut self, dir: &Path, roles: &[(usize, i32)]) {
        self.events(&format!("founded {}", dir.display()));
        let role = |(who, role): &(usize, i32)| format!("role {who} {role}");
        self.0.tell_all(&roles.iter().map(role).collect::<Vec<_>>());
    }

    /// What happens in the bank of the guilds, and whether it took it.
    pub fn visits_vault(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let argument = hex(visit.argument.as_bytes());
        let request = format!("vault {} {} {argument}", visit.who, visit.command);
        let events = self.events(&request);
        (events, self.0.ask("served") == "1")
    }

    pub fn state_of_guilds(&mut self) -> State {
        let answer = self.0.ask("of_guilds");
        type InHex = (Vec<(i32, String, String, i64, i64)>, Vec<(i32, i32, i64)>);
        let (guilds, people): InHex =
            serde_json::from_str(&answer).unwrap_or_else(|why| panic!("{why}: {answer}"));
        let is = |(state, name, about, gold, experience): (i32, String, String, i64, i64)| {
            let [name, about] = [name, about].map(|text| Text::from(unhex(&text)));
            (state, name, about, gold, experience)
        };
        (guilds.into_iter().map(is).collect(), people)
    }
}
