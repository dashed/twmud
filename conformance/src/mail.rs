//! Letters and saves on the side of `game`, as files in memory, and what people read who ask for
//! letters or send some, in a small land and in the C++ server (`drive/mail.h`).

use std::mem;
use std::path::Path;

use game::mail::{self, Done, Letters, Mailing};
use game::player::ToWrite;
use game::player::away::{Saves, ToDelete};
use game::player::saving::{IN_THE_GAME, Saving};
use game::save::{FileName, Installed};
use game::session::Name;
use game::world::live::{CannotPut, Item, ItemId, Place, World};

use crate::commands::hex;
use crate::disk::{Files, New};
use crate::playable::plain_character;
use crate::telling::{self, Event, Server};

/// The room of whoever is saved while they play: `AUTO_RENT`.
pub const NO_ROOM: i32 = -2;

pub fn letters_of(name: &str) -> String {
    format!("mail/{name}")
}

pub fn save_of(name: &str) -> String {
    format!("save/{name}")
}

impl Files {
    /// What somebody is and has takes the place of their last save, or the log says why it cannot.
    pub fn save(&mut self, world: &mut World, save: ToWrite) -> Option<Installed> {
        match save.install(world, self) {
            Ok(installed) => Some(installed),
            Err(failed) => {
                self.log.push(format!("{:?}", failed.why));
                None
            }
        }
    }
}

impl Saves for Files {
    type Error = &'static str;
    type Disk<'a> = New<'a>;

    fn save_of(&mut self, who: &FileName) -> Result<Option<Vec<u8>>, &'static str> {
        Ok(self.all.get(&save_of(who.as_str())).cloned())
    }

    fn new_save(&mut self, who: &FileName) -> New<'_> {
        self.new_file(save_of(who.as_str()))
    }

    fn delete_save(&mut self, gone: ToDelete) -> Result<(), &'static str> {
        Files::delete(self, &save_of(gone.of().as_str()))
    }
}

impl Letters for Files {
    fn read(&mut self, to: &FileName) -> Result<Option<Vec<u8>>, &'static str> {
        Ok(self.all.get(&letters_of(to.as_str())).cloned())
    }

    fn disk(&mut self, to: &FileName) -> New<'_> {
        self.new_file(letters_of(to.as_str()))
    }

    fn delete(&mut self, letters: Done) -> Result<(), &'static str> {
        Files::delete(self, &letters_of(letters.of().as_str()))
    }
}

/// The letters of the land of [`telling`](crate::telling), and the saves of its players.
#[derive(Default)]
pub struct Ours {
    pub files: Files,
    /// See [`Server::has_a_disk`].
    pub cannot_save: bool,
}

/// What somebody types, or that they come into the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mails {
    Post,
    Receive,
    Check,
    Comes,
}

impl Server {
    /// Somebody with this name has a save, and is not in the game.
    pub fn is_saved_as(&mut self, name: &str) {
        self.0.tell(&format!("saved_as {}", hex(name.as_bytes())));
    }

    /// In this folder are the files of letters.
    pub fn has_letters_in(&mut self, folder: &Path) {
        self.has_boards_in(folder);
    }

    pub fn mails(&mut self, who: usize, does: Mails, argument: &[u8]) -> Vec<Event> {
        let what = match does {
            Mails::Post => "post",
            Mails::Receive => "receive",
            Mails::Check => "check",
            Mails::Comes => "comes",
        };
        self.events(&format!("mails {what} {who} {}", hex(argument)))
    }
}

impl telling::Ours<'_> {
    pub fn is_saved_as(&mut self, name: &str) {
        let save = plain_character(name).encode();
        let file = save_of(&name.to_ascii_lowercase());
        self.mail.files.all.insert(file, save);
    }

    pub fn mails(&mut self, who: usize, does: Mails, argument: &[u8]) -> Vec<Event> {
        let who = self.land.characters[who];
        match does {
            Mails::Post => mail::sends(self, who, argument),
            Mails::Receive => mail::receives(self, who),
            Mails::Check => mail::checks(self, who, true),
            Mails::Comes => mail::checks(self, who, false),
        }
        self.happened()
    }
}

/// Everybody whose save is written is an [`Event::Saved`].
impl Saving for telling::Ours<'_> {
    fn keeps(&mut self, save: ToWrite) -> Option<Installed> {
        if self.mail.cannot_save {
            return None;
        }
        let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
        let who = self.land.world.find_player(&name).expect("they play");
        let here = save.save().character.room != IN_THE_GAME;
        self.events.push(Event::Saved(self.land.number(who), here));
        // A disk that has no room for a letter has one for a save here.
        let files = &mut self.mail.files;
        let was_full = mem::take(&mut files.is_full);
        let installed = files.save(&mut self.land.world, save);
        files.is_full = was_full;
        installed
    }
}

impl Mailing for telling::Ours<'_> {
    fn letters(&mut self) -> impl Letters {
        &mut self.mail.files
    }

    /// Nothing is heard here.
    fn puts_back(&mut self, item: Item, to: Place) -> Result<ItemId, CannotPut> {
        self.land.world.add_item(item, to)
    }
}
