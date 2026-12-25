//! The texts that the server reads as it starts and only shows.

use game::reading::Help;
use game::session::News;
use game::world::template::{Deeds, Files, LoadError, Writings};
use game::world::text::Text;

pub struct Texts {
    pub writings: Writings,
    pub help: Help,
    pub deeds: Deeds,
}

impl Texts {
    pub fn load(files: &Files) -> Result<Texts, LoadError> {
        let writings = Writings::load(files)?;
        Ok(Texts {
            help: Help::new(&writings.help, &writings.topics),
            deeds: Deeds::load(files)?,
            writings,
        })
    }

    /// What the n-th one who connects reads first. They follow each other: `load_next_greet`.
    pub fn greeting(&self, n: usize) -> &[u8] {
        let greetings = &self.writings.greetings;
        let greeting = n.checked_rem(greetings.len()).map(|at| &greetings[at]);
        greeting.map_or(b"", Text::as_bytes)
    }

    pub fn news(&self) -> News {
        let bytes = |text: &Text| text.as_bytes().to_vec();
        News {
            today: bytes(&self.writings.today),
            for_gods: bytes(&self.writings.today_for_gods),
            story: bytes(&self.writings.background),
        }
    }
}
