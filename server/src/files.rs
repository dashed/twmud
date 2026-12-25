//! The folder `lib`: the world, the texts, and what the server writes there. Nothing else here
//! opens a file.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use game::bans::Bans;
use game::boards::{BoardNumber, Shelf};
use game::calendar::UnixTime;
use game::guilds;
use game::mail::{Done, Letters};
use game::notes::Note;
use game::player::{ToWrite, away::ToDelete};
use game::save::{FileName, Installed, Why};
use game::session::Name;
use game::world::template::{self, Notice};
use machine::install::Place;
use rules::install::{Step, install};

const PLAYERS: &str = "players.d";
const GODS: &str = "gods.d";
const LISTS: &str = "eqlist.d";
const LETTERS: &str = "mail";
const ADDRESSES: &str = "trackchar.list";
const BANS: &str = "ban.list";

pub struct Files {
    lib: PathBuf,
}

/// The last save may still be the one that counts.
#[derive(Debug)]
pub struct NotSure {
    pub why: String,
    /// The new one is in its place, and only a loss of power can bring back the last.
    pub is_there: bool,
}

impl Files {
    pub fn of(lib: &Path) -> Files {
        Files {
            lib: lib.to_owned(),
        }
    }

    /// Those of the world and of the texts. No player's file is opened.
    pub fn of_the_world(&self) -> io::Result<template::Files> {
        let mut files = template::Files::default();
        for name in self.names()? {
            let bytes = fs::read(self.lib.join(&name))?;
            files.insert(name, bytes);
        }
        Ok(files)
    }

    /// The names of the files that [`of_the_world`](Files::of_the_world) reads.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        add_names(&mut names, &self.lib, "")?;
        Ok(names)
    }

    /// The file of this player, if there is one.
    pub fn load(&self, name: &Name) -> io::Result<Option<Vec<u8>>> {
        let Some(name) = FileName::of(name.as_bytes()) else {
            return Ok(None);
        };
        there(fs::read(self.place(&name).name))
    }

    fn place(&self, name: &FileName) -> Place {
        Place::of_player(&self.lib, name.as_str())
    }

    /// This takes the place of the player's last save.
    pub fn keep(&self, save: ToWrite) -> Result<Installed, NotSure> {
        let installed = save.install(|name| self.place(name));
        installed.map_err(|not| NotSure {
            is_there: matches!(&not.why, Why::Disk(failed) if failed.step == Step::FlushFolder),
            why: format!("{:?}", not.why),
        })
    }

    /// The folder of gods gets the save that a god has now, for whoever wants it back.
    pub fn copy_to_gods(&self, god: &Installed) -> io::Result<()> {
        let name = god.of();
        let folder = self.lib.join(GODS).join(name.letter());
        let mut place = Place {
            name: folder.join(name.as_str()),
            new: folder.join(format!("{}.tmp", name.as_str())),
            from: None,
        };
        let save = fs::read(self.place(name).name)?;
        place.install(&save).map(drop)
    }

    /// The letters of everybody.
    pub fn letters(&self) -> impl Letters {
        Post(self)
    }

    /// The save goes, and what else there is of this player.
    pub fn delete(&self, gone: &ToDelete) -> io::Result<()> {
        let name = gone.of();
        for folder in [PLAYERS, GODS, LISTS] {
            let file = self
                .lib
                .join(folder)
                .join(name.letter())
                .join(name.as_str());
            there(fs::remove_file(file))?;
        }
        there(fs::remove_file(self.place(name).new))?;
        Ok(())
    }

    /// Whether anybody has a save.
    pub fn has_players(&self) -> io::Result<bool> {
        for letter in fs::read_dir(self.lib.join(PLAYERS))? {
            let letter = letter?;
            if letter.file_type()?.is_dir() && fs::read_dir(letter.path())?.next().is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Who comes from the same address, if there is such a list.
    pub fn addresses(&self) -> io::Result<Option<Vec<u8>>> {
        there(fs::read(self.lib.join(ADDRESSES)))
    }

    pub fn write_addresses(&self, list: &[u8]) -> io::Result<()> {
        let mut place = Place {
            name: self.lib.join(ADDRESSES),
            new: self.lib.join("trackchar.tmp"),
            from: None,
        };
        place.install(list).map(drop)
    }

    /// None if there is no such file.
    pub fn guilds(&self, file: guilds::File) -> io::Result<Option<Vec<u8>>> {
        there(fs::read(self.place_of_guilds(file).name))
    }

    pub fn write_guilds(&self, file: guilds::File, bytes: &[u8]) -> io::Result<()> {
        self.place_of_guilds(file).install(bytes).map(drop)
    }

    fn place_of_guilds(&self, file: guilds::File) -> Place {
        self.place_of(match file {
            guilds::File::Guilds => "guilds.dat",
            guilds::File::Log => "guilds.log",
        })
    }

    /// The line comes behind all that players have written there.
    pub fn note_down(&self, note: Note, line: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new();
        let file = file.append(true).create(true);
        file.open(self.lib.join(note.file()))?.write_all(line)
    }

    /// The file of one of the texts that gods write.
    pub fn notice(&self, notice: Notice) -> Place {
        self.place_of(notice.file())
    }

    /// The new one is made right beside it.
    fn place_of(&self, name: &str) -> Place {
        Place {
            new: self.lib.join(format!("{name}.tmp")),
            name: self.lib.join(name),
            from: None,
        }
    }

    /// Those of the boards. What goes wrong with one is in the log, at this time.
    pub fn boards(&self, now: UnixTime) -> impl Shelf {
        OnTheShelf { files: self, now }
    }

    /// Who may not come here, if there is such a list.
    pub fn bans(&self) -> io::Result<Option<Bans>> {
        let file = there(fs::read(self.lib.join(BANS)))?;
        Ok(file.map(|file| Bans::read(&file)))
    }

    pub fn write_bans(&self, bans: &Bans) -> Result<(), NotSure> {
        let installed = install(&mut self.place_of(BANS), &bans.write());
        installed.map(drop).map_err(|failed| NotSure {
            is_there: failed.step == Step::FlushFolder,
            why: format!("Cannot write {BANS}: {failed:?}"),
        })
    }
}

struct OnTheShelf<'a> {
    files: &'a Files,
    now: UnixTime,
}

impl OnTheShelf<'_> {
    /// The file of a board, or another one with this behind its name: `board_file`.
    fn name(&self, board: BoardNumber, behind: &str) -> PathBuf {
        self.files.lib.join(format!("{board}.messages{behind}"))
    }
}

impl Shelf for OnTheShelf<'_> {
    type Error = io::Error;
    type Disk<'a>
        = Place
    where
        Self: 'a;

    fn read(&mut self, board: BoardNumber) -> io::Result<Option<Vec<u8>>> {
        there(fs::read(self.name(board, "")))
    }

    fn also_call(&mut self, board: BoardNumber, behind: &str) -> io::Result<bool> {
        match fs::hard_link(self.name(board, ""), self.name(board, behind)) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
            done => done.map(|()| true),
        }
    }

    fn disk(&mut self, board: BoardNumber) -> Place {
        Place {
            name: self.name(board, ""),
            new: self.name(board, ".tmp"),
            from: None,
        }
    }

    fn log(&mut self, line: &str) {
        log(self.now, line.as_bytes());
    }
}

struct Post<'a>(&'a Files);

impl Post<'_> {
    /// `make_mail_filename`
    fn name(&self, to: &FileName, behind: &str) -> PathBuf {
        let folder = self.0.lib.join(LETTERS).join(to.letter());
        folder.join(format!("{}.mail{behind}", to.as_str()))
    }
}

impl Letters for Post<'_> {
    type Error = io::Error;
    type Disk<'a>
        = Place
    where
        Self: 'a;

    fn read(&mut self, to: &FileName) -> io::Result<Option<Vec<u8>>> {
        there(fs::read(self.name(to, "")))
    }

    fn disk(&mut self, to: &FileName) -> Place {
        Place {
            name: self.name(to, ""),
            new: self.name(to, ".tmp"),
            from: None,
        }
    }

    fn delete(&mut self, letters: Done) -> io::Result<()> {
        there(fs::remove_file(self.name(letters.of(), ""))).map(drop)
    }

    fn save_of(&mut self, who: &FileName) -> Option<Vec<u8>> {
        fs::read(self.0.place(who).name).ok()
    }
}

/// A line that cannot be written is lost, as in the C++ server: a full disk is no reason to end the
/// game.
pub fn log(now: UnixTime, text: &[u8]) {
    let now = machine::ctime(now.0);
    let line = [&now[..], b" :: ", text, b"\n"].concat();
    let _ = io::stderr().write_all(&line);
}

/// None if there is no such file.
fn there<T>(done: io::Result<T>) -> io::Result<Option<T>> {
    match done {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        done => done.map(Some),
    }
}

fn add_names(names: &mut Vec<String>, folder: &Path, prefix: &str) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            if template::Files::may_hold(&name) {
                add_names(names, &entry.path(), &format!("{name}/"))?;
            }
        } else if template::Files::is_wanted(&name) {
            names.push(name);
        }
    }
    Ok(())
}
