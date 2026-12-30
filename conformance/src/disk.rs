//! Files in memory, for what the servers of `game` in our tests write, and the saves in a folder that
//! another server reads.

mod transfer;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::{fs, io};

use game::last_corpse::Apart;
use game::player::away::{Saves, ToDelete, ToRead};
use game::save::FileName;
use game::world::live::Stale;
use machine::install::Place;
use rules::install::Disk;

pub const FULL: &str = "No space left on device";
const BROKEN: &str = "Input/output error";

/// What happens as soon as a file is to change whose name begins like this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Fails(String),
    /// The server is killed before that. So whatever it does from then on changes no file.
    Kills(String),
    /// The new file is in its place, and nobody knows whether that will last.
    IsNotFlushed(String),
    /// The disk reports an error at the swap, then cannot be read to find out which save it has.
    SwapUnchecked(String, bool),
    /// The replacement reports an error, but its identity can still be checked.
    SwapReported(String, bool),
}

/// Files by their names. While the disk is full, there is no room for a new one, but one that is there
/// can get another name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub all: BTreeMap<String, Vec<u8>>,
    pub is_full: bool,
    /// These are there, and nobody can read them.
    pub unreadable: BTreeSet<String>,
    pub fault: Option<Fault>,
    pub is_killed: bool,
    pub log: Vec<String>,
    /// These private images endure when Ours discards its world.
    pub(crate) copy_receipt: Option<transfer::Receipt>,
}

impl Files {
    /// The file with this name is to change.
    fn begins(&mut self, name: &str) -> Result<(), &'static str> {
        match &self.fault {
            Some(Fault::Fails(of)) if name.starts_with(of) => return Err(BROKEN),
            Some(Fault::Kills(of)) if name.starts_with(of) => self.is_killed = true,
            _ => {}
        }
        Ok(())
    }

    /// To put a new file in the place of this one.
    pub fn new_file(&mut self, name: String) -> New<'_> {
        New {
            files: self,
            name,
            new: Vec::new(),
            mark: None,
        }
    }

    pub fn delete(&mut self, name: &str) -> Result<(), &'static str> {
        self.delete_step(name)
            .map_err(rules::install::RemovalError::cause)
    }

    pub fn delete_step(
        &mut self,
        name: &str,
    ) -> Result<(), rules::install::RemovalError<&'static str>> {
        use rules::install::RemovalError;
        self.begins(name).map_err(RemovalError::Unconfirmed)?;
        if !self.is_killed {
            self.all.remove(name);
        }
        match &self.fault {
            Some(Fault::IsNotFlushed(of)) if name.starts_with(of) => {
                Err(RemovalError::AfterUnlink(BROKEN))
            }
            _ => Ok(()),
        }
    }
}

/// A new file, which is not among the others yet.
pub struct New<'a> {
    files: &'a mut Files,
    name: String,
    new: Vec<u8>,
    mark: Option<transfer::Mark>,
}

impl New<'_> {
    /// An ordinary writer can be requested with permission obtained
    /// before the transfer. Only the receipt writes its marked images.
    fn available(&self) -> Result<(), &'static str> {
        if self.mark.is_none() {
            self.files.free_name(&self.name)?;
        }
        Ok(())
    }

    fn replace(&mut self) {
        self.files.all.insert(self.name.clone(), self.new.clone());
        if let Some(mark) = self.mark {
            let receipt = self
                .files
                .copy_receipt
                .as_mut()
                .expect("prepared for delivery");
            receipt.replaced(mark, &self.name, &self.new);
        }
    }
}

impl Disk for New<'_> {
    type Error = &'static str;

    fn create(&mut self) -> Result<(), &'static str> {
        self.available()?;
        self.files.begins(&self.name)?;
        if self.files.is_full {
            Err(FULL)
        } else {
            Ok(())
        }
    }

    fn write(&mut self, save: &[u8]) -> Result<(), &'static str> {
        self.available()?;
        self.new = save.to_vec();
        Ok(())
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        self.available()
    }

    fn swap(&mut self) -> Result<(), &'static str> {
        self.available()?;
        if let Some(Fault::SwapReported(of, swapped)) = &self.files.fault
            && self.name == *of
        {
            let swapped = *swapped;
            if swapped {
                self.replace();
            }
            return rules::install::after_swap(Err(BROKEN), Some(1_u8), || Some(u8::from(swapped)));
        }
        if let Some(Fault::SwapUnchecked(of, swapped)) = &self.files.fault
            && self.name == *of
        {
            if *swapped {
                self.replace();
            }
            self.files.unreadable.insert(self.name.clone());
            return Err(BROKEN);
        }
        if !self.files.is_killed {
            self.replace();
        }
        Ok(())
    }

    fn flush_folder(&mut self) -> Result<(), &'static str> {
        self.available()?;
        match &self.files.fault {
            Some(Fault::IsNotFlushed(of)) if self.name.starts_with(of) => Err(BROKEN),
            _ => Ok(()),
        }
    }
}

/// The saves of players in this folder `lib`.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn save(&self, who: &FileName) -> Place {
        Place::of_player(&self.0, who.as_str())
    }
}

impl Saves for Folder {
    type Error = io::Error;
    type Disk<'a> = Place;

    fn save_of(&mut self, who: ToRead<'_>) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.save(who.of()).name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            file => file.map(Some),
        }
    }

    fn new_save(&mut self, who: &FileName, _: Apart) -> Place {
        self.save(who)
    }

    fn pending_save() -> Self::Error {
        io::Error::other("unconfirmed death")
    }

    fn delete_save(&mut self, gone: ToDelete) -> io::Result<()> {
        fs::remove_file(self.save(gone.of()).name)
    }

    /// Nobody who has these files makes a copy of a corpse.
    fn remove_corpse(&mut self, gone: &Stale) -> io::Result<()> {
        unreachable!("{gone:?}");
    }
}
