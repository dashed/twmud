//! The guilds in a small land: what the C++ server does (`drive/guildhall.h`), and what is in a world of
//! `game`.

use std::path::Path;

use game::commands::CommandNumber;
use game::guilds::{self, File, bank, file, log};
use game::sight::View;
use game::world::live::money::Purse;
use game::world::live::{CharacterId, Guild, World};
use game::world::text::Text;

use crate::bank::Visit;
use crate::commands::{hex, unhex};
use crate::telling::{Event, Ours, Server};

/// One of them: its `GUILD_*`, name, description, gold and experience.
pub type About = (i32, Text, Text, i64, i64);

/// The guilds from 1 on, and of each character the number and the flags that their save would have, and
/// their experience.
pub type State = (Vec<About>, Vec<(i32, i32, i64)>);

/// The two files, by what the server calls them.
pub const FILES: [(File, &str); 2] = [(File::Guilds, "guilds.dat"), (File::Log, "guilds.log")];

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

impl guilds::Scene for Ours<'_> {
    fn saves(&mut self, who: CharacterId) {
        self.was_saved(who, false);
    }

    fn saves_here(&mut self, who: CharacterId) {
        self.was_saved(who, true);
    }

    fn writes(&mut self, file: File, bytes: &[u8]) -> bool {
        if self.disk_is_full {
            return false;
        }
        self.files.retain(|(other, _)| *other != file);
        self.files.push((file, bytes.to_vec()));
        true
    }
}

impl Ours<'_> {
    /// See [`Server::opens_guilds`]. These are the bytes of the files.
    pub fn opens_guilds(&mut self, [guilds, entries]: [&[u8]; 2]) {
        let records = file::read(guilds).unwrap_or_else(|why| panic!("{why}"));
        let opened = self.land.world.open_guilds(records, log::read(entries));
        opened.expect("no more gold than there can be");
    }

    pub fn visits_vault(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let command = CommandNumber(visit.command);
        let took = bank::command(self, who, command, visit.argument.as_bytes());
        (self.happened(), took)
    }

    /// What has been written since the start.
    pub fn written(&self, file: File) -> Option<&[u8]> {
        let mut all = self.files.iter();
        all.find_map(|(other, bytes)| (*other == file).then_some(bytes.as_slice()))
    }

    pub fn state_of_guilds(&self) -> State {
        let world = self.world();
        let of = |who: &CharacterId| {
            let papers = world.player_of(*who).map(|player| &player.guild.papers);
            let (number, flags) = papers.map_or((0, 0), |papers| (papers.number, papers.flags));
            let is = world.character(*who).expect("they are there");
            (number, flags, is.life().experience())
        };
        let people = self.land.characters.iter().map(of).collect();
        (all_of(world), people)
    }
}
