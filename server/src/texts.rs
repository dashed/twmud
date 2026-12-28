//! Texts shown to players, read at startup and again at the request of a god.

use game::reading::Help;
use game::world::template::{Deeds, Files, LoadError, Page, Reloaded, TextFile, Writings};
use game::world::text::Text;

#[derive(Clone)]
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

    /// The help is always that of the page and topics in these writings.
    pub fn reread(&mut self, file: TextFile, files: &Files) -> Result<Reloaded, LoadError> {
        let got = file.replace(files, &mut self.writings, &mut self.deeds)?;
        if matches!(file, TextFile::Topics | TextFile::Page(Page::Help)) {
            self.help = Help::new(&self.writings.help, &self.writings.topics);
        }
        Ok(got)
    }

    /// What somebody reads as they come in.
    pub fn today(&self, for_gods: bool) -> &Text {
        match for_gods {
            true => &self.writings.today_for_gods,
            false => &self.writings.today,
        }
    }
}
