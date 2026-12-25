//! The guilds in a small land: what the C++ server does (`drive/guildhall.h`), and what is in a world of
//! `game`.

use std::path::Path;

use game::world::live::money::Purse;
use game::world::live::{Guild, World};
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

/// What the world has, as [`Server::state_of_guilds`] says it.
pub fn all_of(world: &World) -> Vec<About> {
    let about = |guild: Guild| {
        let gold = world.gold_in(Purse::Guild(guild)).unwrap_or_default();
        match world.about_guild(guild) {
            Some(is) => {
                let [name, description] = [&is.name, &is.description].map(Text::clone);
                let state = if world.is_guild_open(guild) { 2 } else { 4 };
                (state, name, description, gold, is.experience)
            }
            None => (1, Text::default(), Text::default(), gold, 0),
        }
    };
    Guild::all().map(about).collect()
}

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

    /// Both files are written: the guilds, and the log with this at its end, which somebody has done.
    pub fn writes_guilds(&mut self, name: &str, deed: i32, amount: u32, guild: i32) {
        self.0.tell("kept");
        self.0
            .tell(&format!("noted {name} {deed} {amount} {guild}"));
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
