//! The folder `lib`: the world, the texts, and what the server writes there. Nothing else here
//! opens a file.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use game::bans::Bans;
use game::boards::{BoardNumber, Shelf};
use game::calendar::UnixTime;
use game::channels::log::not_written;
use game::gods::building::{Leaf, Source};
use game::guilds;
use game::last_corpse::{Apart, Corpses, transfer};
use game::mail::{self, Done, Letters};
use game::notes::{End, Full, Line, Note};
use game::player::away::{Saves, ToDelete, ToRead};
use game::player::readings;
use game::player::renaming::HeldNames;
use game::save::{FileName, Installed};
use game::session::{Name, NotRenamed};
use game::world::live::{CharacterId, Stale, World};
use game::world::template::{self, Notice, TextFile};
use game::world::text::Text;
use machine::install::handover::{self, CORPSE};
use machine::install::{Place, collection, remove, rename};
use rules::install::{Disk, Failed, KeptError, Step, install, keeping_previous};

const PLAYERS: &str = "players.d";
const GODS: &str = "gods.d";
const LISTS: &str = "eqlist.d";
/// `tw` looks here at each start.
const CRASHED: &str = "panic.d";
const ADDRESSES: &str = "trackchar.list";
const BANS: &str = "ban.list";
const STATS: &str = "stats";

/// Only the launcher supplies pathnames for an explicit recording or
/// a replay of a particular run. A new recording cannot replace a file.
pub fn new_recording(path: &Path) -> Result<machine::install::timeline::Part, String> {
    machine::install::timeline::Part::first(path)
        .map_err(|why| format!("cannot start recording: {why}"))
}

pub fn recording(path: &Path) -> Result<impl Read + use<>, String> {
    File::open(path).map_err(|why| format!("cannot read the recording: {why}"))
}

/// In replay mode the launcher passes its viewing socket on descriptor zero.
/// No descriptor number from the recording is ever used.
pub fn viewer() -> Result<impl Write, String> {
    use std::os::fd::AsFd;
    io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map(File::from)
        .map_err(|why| why.to_string())
}

/// The relative name used in messages about a player's save.
pub fn player_file(name: &FileName) -> String {
    format!("{PLAYERS}/{}/{}", name.letter(), name.as_str())
}

fn god_file(name: &FileName) -> String {
    format!("{GODS}/{}/{}", name.letter(), name.as_str())
}

fn held() -> io::Error {
    io::Error::other("a player file needs recovery")
}

/// One directory entry. ReadPlayer opens it as found. Only the later
/// count_save and ordinary reads use the player's canonical file.
pub(crate) struct Listed {
    file: FileName,
    folder: OsString,
    leaf: OsString,
}

impl Listed {
    pub(crate) fn file(&self) -> &FileName {
        &self.file
    }

    pub(crate) fn source<'a>(&self, bytes: &'a [u8]) -> readings::Source<'a> {
        readings::Source::listed(
            bytes,
            &self.file,
            self.folder.as_bytes(),
            self.leaf.as_bytes(),
        )
    }

    pub(crate) fn label(&self) -> String {
        let folder = self.folder.to_string_lossy();
        let leaf = self.leaf.to_string_lossy();
        format!("{PLAYERS}/{folder}/{leaf}")
    }
}

pub struct Files {
    changing: HeldNames,
    owed: Cell<Option<handover::Owed>>,
    lib: PathBuf,
    /// Say once when a report cannot be written, then once at the next failure after recovery.
    failed_reports: Cell<BTreeSet<&'static str>>,
    /// Something is broken, and no save goes over a last one any more.
    is_crash: bool,
}

/// The last file may still be the one that counts.
#[derive(Debug)]
pub struct NotSure {
    pub why: String,
    /// The new one is in its place, and only a loss of power can bring back the last.
    pub is_there: bool,
}

/// Only these files take lines. Other files are replaced whole.
enum Addition<'a> {
    Note(Note, &'a Line),
    Collector,
    Report(readings::Entry<'a>),
    Action(&'a game::actions::Line),
}

/// `file_log` tells the gods at once if the file did not open. A full file, like a report
/// that could not be written, gets one line in the server log until it works again.
enum AppendError {
    Open(io::Error),
    Write(io::Error),
}

impl AppendError {
    fn cause(self) -> io::Error {
        match self {
            Self::Open(why) | Self::Write(why) => why,
        }
    }
}

impl Files {
    pub fn of(lib: &Path) -> Files {
        Files {
            lib: lib.to_owned(),
            failed_reports: Cell::default(),
            is_crash: false,
            changing: HeldNames::default(),
            owed: Cell::new(None),
        }
    }

    /// Only the launcher does recovery under the library lock.
    pub fn names_are_settled(&self) -> io::Result<()> {
        machine::install::ready(&self.lib)
    }

    /// Those of the world and of the texts. No player's file is opened.
    pub fn of_the_world(&self, specials: template::Specials) -> io::Result<template::Files> {
        let mut files = template::Files::for_game(specials);
        for name in self.names()? {
            if !specials.reads(&name) {
                continue;
            }
            let bytes = fs::read(self.lib.join(&name))?;
            files.insert(name, bytes);
        }
        Ok(files)
    }

    /// One greeting, or the first again when there are no more.
    pub fn greet(&self, order: &mut template::Greetings) -> (Text, Option<String>) {
        order.greet(|name, again| match File::open(self.lib.join(name)) {
            Ok(file) => Some(io::BufReader::new(file)),
            Err(why) => {
                if again {
                    let _ = writeln!(io::stderr(), "{name}: {why}");
                }
                None
            }
        })
    }

    /// One file of texts a god asks to read again. Only these fixed names are opened.
    pub fn text(&self, file: TextFile) -> template::Files {
        let name = file.name();
        let mut files = template::Files::default();
        match fs::read(self.lib.join(name)) {
            Ok(bytes) => files.insert(name, bytes),
            Err(why) if matches!(file, TextFile::Page(_)) => {
                // file_to_string reports a missing file only to stderr.
                let _ = writeln!(io::stderr(), "{name}: {why}");
            }
            // `not_loaded` says why, to the log and to the god.
            Err(_) => {}
        }
        files
    }

    /// Read only the program files below `progs`. Neither an argument
    /// to a command nor an include is ever passed to the filesystem.
    pub(crate) fn programs(&self) -> template::Files {
        let mut files = template::Files::default();
        let folder = self.lib.join("progs");
        let mut names = Vec::new();
        if !folder.symlink_metadata().is_ok_and(|entry| entry.is_dir())
            || add_names(&mut names, &folder, "progs/").is_err()
        {
            return files;
        }
        for name in names {
            let path = self.lib.join(&name);
            if path.symlink_metadata().is_ok_and(|entry| entry.is_file())
                && let Ok(bytes) = fs::read(&path)
            {
                files.insert(name, bytes);
            }
        }
        files
    }

    /// The names that a normal startup reads.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        add_names(&mut names, &self.lib, "")?;
        Ok(names)
    }

    /// Preparing the past must not write over this game or its undo.
    pub(crate) fn separate(&self, copy: &Path) -> io::Result<()> {
        let own = self.lib.canonicalize()?;
        let copy = copy.canonicalize()?;
        if own.starts_with(&copy) || copy.starts_with(own) {
            return Err(io::Error::other("the game needs a separate folder"));
        }
        Ok(())
    }

    /// Only between pulses, with two independently recovered directories.
    pub(crate) fn exchange(
        &mut self,
        next: &mut Self,
        active: &machine::install::timeline::Folder,
        returning: &machine::install::timeline::Folder,
        prepared: Option<(machine::install::timeline::Candidate, UnixTime)>,
    ) -> io::Result<machine::recording::Exchanged> {
        if self.is_crash || next.is_crash || self.changing.reserved() || next.changing.reserved() {
            return Err(held());
        }
        active.check(&self.lib)?;
        returning.check(&next.lib)?;
        self.names_are_settled()?;
        next.names_are_settled()?;
        if let Some((copy, stamp)) = prepared {
            next.lib = copy.shelve(&next.lib, stamp.0.max(0) as u64)?;
        }
        let receipt = machine::recording::exchange_and_flush(&self.lib, &next.lib)?;
        std::mem::swap(&mut self.lib, &mut next.lib);
        Ok(receipt)
    }

    /// Includes a confirmed player whose old source still needs cleanup.
    pub(crate) fn has_reservation(&self) -> bool {
        self.changing.reserved()
    }

    pub fn reserved_player(&self) -> Option<CharacterId> {
        self.changing.who()
    }

    /// One reservation covers the publication, any unconfirmed directory
    /// writes and the final handoff. A failed cleanup can retain an exact
    /// receipt while the same player continues to save.
    fn keep_corpse_transfer(
        &self,
        now: UnixTime,
        job: CopyJob<'_>,
    ) -> transfer::ResultOf<io::Error> {
        use game::player::renaming::{CopyResult, CopyWrite};
        use handover::{Blocked, Body, Completion};
        use rules::install::collection::Owner;
        use transfer::{Movement, ResultOf};

        let (who, name, action) = match &job {
            CopyJob::Save(save) => {
                let action = match save.movement() {
                    Movement::Death(_) => CopyWrite::Death,
                    Movement::Pickup { .. } => CopyWrite::Pickup,
                    Movement::Continue => CopyWrite::Continuing,
                };
                (save.who(), save.image().0, action)
            }
            CopyJob::Retire(due) => (due.who(), due.name(), CopyWrite::Continuing),
        };
        if self.is_crash {
            return ResultOf::Previous(held());
        }
        let collecting = match action {
            CopyWrite::Pickup => self.changing.collecting_pickup(who, name),
            _ => None,
        };
        if collecting.is_none() && !self.changing.starts_corpse_transfer(who, name, action) {
            return ResultOf::Previous(held());
        }

        let prior = || self.owed.take().ok_or_else(|| Blocked::Checking(held()));
        let result = match &job {
            CopyJob::Retire(_) => match prior() {
                Ok(receipt) => receipt.finish_corpse_save(name),
                Err(why) => Err(why),
            },
            CopyJob::Save(save) => {
                let (_, bytes) = save.image();
                match save.movement() {
                    Movement::Death(image) => {
                        handover::save_with_corpse(&self.lib, name, bytes, Body::Death(image))
                    }
                    Movement::Pickup {
                        previous,
                        remaining,
                    } => {
                        let remaining = *remaining;
                        let loot = match collecting {
                            Some(letters) => Body::Collecting {
                                previous,
                                remaining,
                                letters,
                            },
                            None => Body::Loot {
                                previous,
                                remaining,
                            },
                        };
                        handover::save_with_corpse(&self.lib, name, bytes, loot)
                    }
                    Movement::Continue => match prior() {
                        Ok(receipt) => receipt.continue_corpse_save(name, bytes),
                        Err(why) => Err(why),
                    },
                }
            }
        };
        let (release, outcome) = match result {
            Err(why) => {
                // Leave the reservation in Writing. The launcher must
                // determine the decision before either name is touched.
                let why = io::Error::other(format!("Corpse transfer needs recovery: {why:?}"));
                log(now, why.to_string().as_bytes());
                return ResultOf::Interrupted(why);
            }
            Ok(Completion::Owed(receipt, why)) => {
                self.owed.set(Some(receipt));
                log(
                    now,
                    format!("Corpse cleanup still required: {why:?}").as_bytes(),
                );
                (CopyResult::Cleanup, ResultOf::Owed)
            }
            Ok(Completion::Settled(done)) if done.owner == Owner::Transferred => {
                if done.prepared.is_some() || done.first.is_some() {
                    log(
                        now,
                        format!("Corpse transfer completed: {done:?}").as_bytes(),
                    );
                }
                (CopyResult::Settled, ResultOf::Settled)
            }
            Ok(Completion::Settled(done)) => {
                let release = match action {
                    CopyWrite::Death => CopyResult::RetryDeath,
                    CopyWrite::Pickup => CopyResult::Settled,
                    CopyWrite::Continuing => return ResultOf::Interrupted(held()),
                };
                let why = io::Error::other(format!("Corpse transfer refused: {done:?}"));
                (release, ResultOf::Previous(why))
            }
        };
        let resolved = if collecting.is_some() {
            let answer = match &outcome {
                ResultOf::Settled => Owner::Transferred,
                ResultOf::Previous(_) => Owner::Previous,
                _ => return ResultOf::Interrupted(held()),
            };
            self.changing.pickup_answer(who, name, answer)
        } else {
            self.changing.ends_corpse_transfer(who, name, release)
        };
        if !resolved {
            return ResultOf::Interrupted(held());
        }
        outcome
    }

    /// Only the online pair owner has both final images and a corpse
    /// clearance. Release both together, or leave them for the launcher.
    pub fn keep_delivery(
        &mut self,
        pair: game::player::saving::handover::Pair,
        world: &mut World,
        apart: Apart,
        now: UnixTime,
        report: &mut Option<String>,
        copies: &mut Vec<String>,
    ) -> Option<game::player::saving::handover::Outcome> {
        use game::player::saving::handover::{Outcome, To};
        use machine::install::handover::{self, Target};
        use rules::install::collection::Owner;

        if self.is_crash {
            return None;
        }
        let (from, target) = pair.files();
        let (kind, to, bytes, recipient) = match target {
            To::Hand(body) => (Target::Player, &body.name, &body.bytes, Some(body)),
            To::Letters { name, bytes, .. } => (Target::Letters, name, bytes, None),
        };
        if !self
            .changing
            .giving(from.who, &from.name, to, recipient.map(|to| to.who))
        {
            return Some(Outcome::Recovering);
        }
        let done = match handover::deliver(&self.lib, kind, &from.name, to, &from.bytes, bytes) {
            Ok(done) => done,
            Err(why) => {
                *report = Some(format!("A delivery needs recovery: {why:?}"));
                return Some(Outcome::Recovering);
            }
        };
        if done.prepared.is_some() || done.first.is_some() {
            *report = Some(format!("Delivery decision: {done:?}"));
        }
        if done.owner == Owner::Transferred {
            let mut reports = self.of_players(now);
            for player in recipient.into_iter().chain(std::iter::once(from)) {
                player.list_after_delivery(&mut reports);
                if player.god()
                    && let Err(why) = self.copy_god_file(&player.name)
                {
                    copies.push(why);
                }
            }
        }
        let (sender, recipient) = (*from.name, **to);
        self.changing
            .delivery_settled(&sender, &recipient, done.owner, |_| {
                pair.record_delivery(world, apart);
            })
    }

    pub fn skips_save(&self, who: CharacterId) -> bool {
        self.changing.skips(who)
    }

    pub fn starts_collection(&mut self, who: CharacterId, request: &mail::Collection<'_>) -> bool {
        !self.is_crash && self.changing.collecting_mail(who, request)
    }

    pub fn unconfirmed_save(&mut self, failed: game::player::NotInstalled<io::Error>) {
        self.changing.unconfirmed_save(failed);
    }

    pub fn ends_collection(
        &mut self,
        receipt: mail::Receipt,
        world: &mut World,
        now: UnixTime,
    ) -> Result<
        (rules::install::collection::Owner, Option<collection::Cause>),
        (collection::Cause, collection::Cause),
    > {
        let Some(to) = self.changing.awaiting_collection() else {
            return Err((
                collection::Cause::MissingReceipt,
                collection::Cause::MissingReceipt,
            ));
        };
        let saved = receipt.installed().is_some_and(|saved| to.eq(saved.of()));
        let result = if self.changing.has_pickup_receipt() {
            if !saved {
                return Err((
                    collection::Cause::MissingReceipt,
                    collection::Cause::MissingReceipt,
                ));
            }
            collection::settle_pickup(&self.lib, &to)
        } else {
            collection::settle(&self.lib, &to, saved)
        };
        if let Ok((owner, _)) = &result
            && let Some(list) = self
                .changing
                .resolve_collection(&to, *owner, world, |world| receipt.take_back(world))
        {
            list.report(&mut self.of_players(now));
        }
        result
    }

    pub fn name_result(&mut self, result: &Result<(), NotRenamed<String>>) {
        self.changing.answered(result);
    }

    fn available(&self, name: &FileName) -> io::Result<()> {
        if !self.changing.available(name) {
            return Err(held());
        }
        Ok(())
    }

    pub fn has_player_file(&self, name: &FileName) -> io::Result<bool> {
        self.available(name)?;
        there(fs::symlink_metadata(self.place(name).name)).map(|it| it.is_some())
    }

    pub fn move_name(
        &mut self,
        who: CharacterId,
        old: &FileName,
        new: &FileName,
        god: bool,
        now: UnixTime,
    ) -> Result<rename::Answer, rename::Unsettled> {
        if !self.changing.hold(who, old, new) {
            return Err(rename::Unsettled {
                first: held(),
                again: None,
            });
        }
        let moved = rename::change(&self.lib, old, new)?;
        if matches!(moved, rename::Answer::Changed(_)) {
            // Neither the old list nor a god's copy decides who plays.
            // A successful save makes the god a fresh copy.
            if god {
                let from = self.lib.join(god_file(old));
                let to = self.lib.join(god_file(new));
                if let Err(why) = rename::move_copy(&from, &to) {
                    log(
                        now,
                        format!("Could not move a god's copy: {why}").as_bytes(),
                    );
                }
            }
            if let Err(why) = self.discard_list(old) {
                log(
                    now,
                    format!("Could not remove the old equipment list: {why}").as_bytes(),
                );
            }
        }
        Ok(moved)
    }

    fn discard_list(&self, name: &FileName) -> io::Result<()> {
        remove(&self.equipment_list(name)).map(drop)
    }

    /// The one file of this player, which each save of theirs goes to.
    fn place(&self, name: &FileName) -> Place {
        match self.is_crash {
            true => Files::place_in(&self.lib.join(CRASHED), name),
            false => Place::of_player(&self.lib, name.as_str()),
        }
    }

    fn place_in(folder: &Path, name: &FileName) -> Place {
        Place {
            name: folder.join(name.as_str()),
            new: folder.join(format!("{}.tmp", name.as_str())),
            from: None,
        }
    }

    /// The world is broken. From now on every save goes beside the last one of its player and never over
    /// it, and `tw` compares both at the next start: `panic_saving` in recept.c.
    pub fn saves_beside(&mut self) {
        self.is_crash = true;
    }

    /// There is a folder for the saves of a crash. Nobody has to make it then.
    pub fn is_ready_for_a_crash(&self) -> io::Result<()> {
        let made = fs::DirBuilder::new()
            .mode(0o700)
            .create(self.lib.join(CRASHED));
        match made {
            Err(why) if why.kind() != ErrorKind::AlreadyExists => Err(why),
            _ => Ok(()),
        }
    }

    /// The folder of gods gets the save that a god has now, for whoever wants it back. In a crash it stays
    /// as it is.
    pub fn copy_to_gods(&self, god: &Installed) -> Result<(), String> {
        self.copy_god_file(god.of())
    }

    fn copy_god_file(&self, name: &FileName) -> Result<(), String> {
        if self.is_crash {
            return Ok(());
        }
        let file = god_file(name);
        // write_copy reads the original while writing the new file.
        let save = fs::read(self.place(name).name).map_err(|why| {
            not_written(
                &file,
                &Failed {
                    step: Step::Write,
                    why,
                },
            )
        })?;
        self.install_file(&file, &save)
    }

    /// The saves of players, the letters for them, and the copy of the last corpse. What goes wrong with
    /// that is in the log, at this time.
    pub fn of_players(&self, now: UnixTime) -> OfPlayers<'_> {
        OfPlayers {
            files: self,
            now,
            copy: None,
            save: None,
        }
    }

    /// Whoever has a save.
    pub fn players(&self) -> io::Result<Vec<Name>> {
        let mut players: Vec<_> = self
            .entries()?
            .into_iter()
            .map(|found| Name::saved(found.file.as_str().into()))
            .collect();
        players.sort_by_key(|name| name.as_bytes()[0]);
        Ok(players)
    }

    /// ReadPlayer visits the letters in order, and each directory in the order of readdir.
    pub(crate) fn listed_players(&self) -> io::Result<Vec<Listed>> {
        let mut entries = self.entries()?;
        entries.retain(|one| matches!(one.folder.as_bytes(), [b'a'..=b'z']));
        entries.sort_by_key(|one| one.folder.as_bytes()[0]);
        Ok(entries)
    }

    fn entries(&self) -> io::Result<Vec<Listed>> {
        let mut found = Vec::new();
        for letter in fs::read_dir(self.lib.join(PLAYERS))? {
            let letter = letter?;
            if !letter.file_type()?.is_dir() {
                continue;
            }
            for file in fs::read_dir(letter.path())? {
                let leaf = file?.file_name();
                // Beside them lie the ends of saves that were interrupted, and copies.
                if let Some(file) = FileName::of(leaf.as_bytes()) {
                    found.push(Listed {
                        file,
                        folder: letter.file_name(),
                        leaf,
                    });
                }
            }
        }
        Ok(found)
    }

    pub(crate) fn read_listed(&self, found: &Listed) -> io::Result<Option<Vec<u8>>> {
        self.available(found.file())?;
        there(fs::read(self.lib.join(found.label())))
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
        there(fs::read(self.lib.join(Self::guild_file(file))))
    }

    pub fn write_guilds(&self, file: guilds::File, bytes: &[u8]) -> Result<(), String> {
        self.install_file(Self::guild_file(file), bytes)
    }

    fn guild_file(file: guilds::File) -> &'static str {
        match file {
            guilds::File::Guilds => "guilds.dat",
            guilds::File::Log => "guilds.log",
        }
    }

    /// Only open the file, preserving every line.
    pub(crate) fn start_stats(&self) -> io::Result<()> {
        self.append(Addition::Collector).map_err(AppendError::cause)
    }

    pub(crate) fn reset_stats(&self) -> io::Result<()> {
        remove(&self.lib.join(STATS)).map(drop)
    }

    /// The line comes behind all that is written there, unless the file is full.
    pub fn note_down(&self, note: Note, line: &Line) -> io::Result<()> {
        self.append(Addition::Note(note, line))
            .map_err(AppendError::cause)
    }

    pub(crate) fn record(&self, now: UnixTime, entry: readings::Entry<'_>) {
        let name = entry.report().file();
        self.recorded(now, name, self.append(Addition::Report(entry)));
    }

    pub(crate) fn action(&self, now: UnixTime, line: &game::actions::Line) -> io::Result<()> {
        match self.append(Addition::Action(line)) {
            Err(AppendError::Open(why)) => Err(why),
            result => {
                self.recorded(now, line.file(), result);
                Ok(())
            }
        }
    }

    fn recorded(&self, now: UnixTime, name: &'static str, result: Result<(), AppendError>) {
        // At most the nine fixed names can appear here.
        let mut failed = self.failed_reports.take();
        match result {
            Ok(()) => {
                failed.remove(name);
            }
            Err(why) if failed.insert(name) => {
                log(
                    now,
                    format!("Could not write {name}: {}", why.cause()).as_bytes(),
                );
            }
            Err(_) => {}
        }
        self.failed_reports.set(failed);
    }

    fn protect_report(file: &File, current: &fs::Metadata) -> io::Result<()> {
        if !current.is_file() || current.nlink() != 1 {
            return Err(io::Error::other("expected an ordinary, separate report"));
        }
        // Never widen an old permission. A previous report may have been readable by others.
        if current.mode() & 0o077 != 0 {
            let mut mode = current.permissions();
            mode.set_mode(current.mode() & 0o600);
            file.set_permissions(mode)?;
        }
        Ok(())
    }

    fn equipment_list(&self, name: &FileName) -> PathBuf {
        self.lib.join(LISTS).join(name.letter()).join(name.as_str())
    }

    /// The operator may have provided a folder for this letter. A panic
    /// save leaves the report from the last ordinary save alone.
    fn write_equipment_list(&self, who: &FileName, save: &game::player::ToWrite) -> io::Result<()> {
        if self.is_crash {
            return Ok(());
        }
        let Some(file) = there(
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(machine::install::REPORT_FLAGS)
                .open(self.equipment_list(who)),
        )?
        else {
            return Ok(());
        };
        // Open without truncating so that we can check the file first.
        Self::protect_report(&file, &file.metadata()?)?;
        file.set_len(0)?;
        let mut out = io::BufWriter::new(file);
        save.write_equipment(&mut out)?;
        out.flush()
    }

    fn append(&self, addition: Addition<'_>) -> Result<(), AppendError> {
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        let (path, private) = match &addition {
            Addition::Collector => {
                return options
                    .open(self.lib.join(STATS))
                    .map(drop)
                    .map_err(AppendError::Open);
            }
            Addition::Note(note, _) => (self.lib.join(note.file()), false),
            Addition::Report(entry) => (self.lib.join(entry.report().file()), true),
            Addition::Action(line) => (self.lib.join("../logs").join(line.file()), true),
        };
        if private {
            options
                .mode(0o600)
                .custom_flags(machine::install::REPORT_FLAGS);
        }
        // The four action files use the old a+ access.
        options.read(matches!(&addition, Addition::Action(_)));
        let mut file = options.open(path).map_err(AppendError::Open)?;
        let current = file.metadata().map_err(AppendError::Write)?;
        if private {
            Self::protect_report(&file, &current).map_err(AppendError::Write)?;
        }
        let line = match &addition {
            Addition::Collector => return Ok(()),
            Addition::Note(_, line) => line.behind(current.len()).map(Some),
            Addition::Report(entry) => entry.behind(current.len()),
            Addition::Action(line) => line.behind(current.len()).map(Some),
        }
        .map_err(|Full| AppendError::Write(io::Error::other("it is full")))?;
        match line {
            None => file.set_len(0),
            Some(line) => file.write_all(line),
        }
        .map_err(AppendError::Write)
    }

    /// The end of what is written there.
    pub fn last_notes(&self, note: Note) -> io::Result<End> {
        let mut file = File::open(self.lib.join(note.file()))?;
        let before = file.metadata()?.len().saturating_sub(End::MOST as u64);
        file.seek(SeekFrom::Start(before))?;
        let mut bytes = Vec::new();
        file.take(End::MOST as u64).read_to_end(&mut bytes)?;
        Ok(End {
            bytes,
            has_more: before > 0,
        })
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

    fn install_file(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        install(&mut self.place_of(name), bytes)
            .map(drop)
            .map_err(|failed| not_written(name, &failed))
    }

    /// Those of the boards.
    pub fn boards(&self) -> impl Shelf {
        OnTheShelf { files: self }
    }

    /// The directory itself must be a directory, and an existing destination a plain file.
    fn builder_file<'a>(
        &self,
        directory: &str,
        parts: impl IntoIterator<Item = Leaf<'a>>,
        extension: &[u8],
    ) -> io::Result<PathBuf> {
        let mut file = self.lib.join(directory);
        for part in parts {
            if !fs::symlink_metadata(&file)?.is_dir() {
                return Err(io::Error::other("no such builder directory"));
            }
            file.push(std::ffi::OsStr::from_bytes(part.bytes()));
        }
        file.as_mut_os_string()
            .push(std::ffi::OsStr::from_bytes(extension));
        if there(fs::symlink_metadata(&file))?.is_some_and(|it| !it.is_file()) {
            return Err(io::Error::other("no such builder file"));
        }
        Ok(file)
    }

    /// Builders choose their own file names. Even a name ending in .tmp can
    /// be another area. The library lock covers the choice and the installation.
    fn builder_place(name: PathBuf, reserved: Option<&Path>) -> io::Result<Place> {
        for n in 0..=u32::MAX {
            let new = name.with_file_name(format!(".building {n}"));
            if reserved == Some(new.as_path()) {
                continue;
            }
            if there(fs::symlink_metadata(&new))?.is_none() {
                return Ok(Place {
                    name,
                    new,
                    from: None,
                });
            }
        }
        Err(io::Error::other("no temporary name for a builder's file"))
    }

    fn failure(place: &Place, failed: Failed<io::Error>) -> io::Error {
        let Failed { step, why } = failed;
        if !matches!(step, Step::Create | Step::FlushFolder) {
            let _ = remove(&place.new);
        }
        let what = format!("{step:?} for {}: {why}", place.name.display());
        io::Error::new(why.kind(), what)
    }

    pub fn write_zone(&self, leaf: &Leaf, bytes: &[u8]) -> io::Result<()> {
        let name = self.builder_file("zone", [*leaf], b"")?;
        let mut place = Self::builder_place(name, None)?;
        install(&mut place, bytes)
            .map(drop)
            .map_err(|why| Self::failure(&place, why))
    }

    pub fn read_rooms(&self, source: &Source) -> io::Result<Vec<u8>> {
        fs::read(self.builder_file("world", source.parts(), b"")?)
    }

    pub fn write_rooms(&self, leaf: &Leaf, bytes: &[u8]) -> io::Result<()> {
        let name = self.builder_file("world", [*leaf], b"")?;
        let mut place = Self::builder_place(name, None)?;
        let Some(was) = there(fs::read(&place.name))? else {
            return install(&mut place, bytes)
                .map(drop)
                .map_err(|why| Self::failure(&place, why));
        };
        let old = self.builder_file("world", [*leaf], b".bak")?;
        let mut previous = Self::builder_place(old, Some(&place.new))?;
        keeping_previous(&mut place, bytes, &mut previous, &was)
            .map(drop)
            .map_err(|failure| match failure {
                KeptError::Previous(why) => {
                    let _ = remove(&place.new);
                    Self::failure(&previous, why)
                }
                KeptError::Current(why) => Self::failure(&place, why),
            })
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
            why: not_written(BANS, &failed),
        })
    }
}

struct OnTheShelf<'a> {
    files: &'a Files,
}

impl OnTheShelf<'_> {
    /// The file of a board, or another one with this behind its name: `board_file`.
    fn name(&self, board: BoardNumber, behind: &str) -> PathBuf {
        self.files.lib.join(format!("{}{behind}", board.file()))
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
}

pub struct OfPlayers<'a> {
    files: &'a Files,
    now: UnixTime,
    copy: Option<(String, bool)>,
    save: Option<(String, bool)>,
}

/// An enclosing command can still be returning after a name change
/// failed. No write can begin at either name while the owner is in doubt.
pub struct PlayerFile(Option<Writing>);

enum Writing {
    Ordinary(Place),
    Collecting(collection::Receipt),
}

impl PlayerFile {
    fn ordinary(place: Option<Place>) -> Self {
        Self(place.map(Writing::Ordinary))
    }

    fn place(&mut self) -> io::Result<&mut dyn Disk<Error = io::Error>> {
        match self.0.as_mut() {
            Some(Writing::Ordinary(file)) => Ok(file),
            Some(Writing::Collecting(file)) => Ok(file),
            None => Err(held()),
        }
    }
}

impl Disk for PlayerFile {
    type Error = io::Error;

    fn create(&mut self) -> io::Result<()> {
        self.place()?.create()
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.place()?.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.place()?.flush()
    }

    fn swap(&mut self) -> io::Result<()> {
        self.place()?.swap()
    }

    fn flush_folder(&mut self) -> io::Result<()> {
        self.place()?.flush_folder()
    }
}

/// Only the game can make these requests. Neither case accepts a path.
enum CopyJob<'a> {
    Save(transfer::Request<'a>),
    Retire(transfer::Cleanup),
}

impl Saves for OfPlayers<'_> {
    type Error = io::Error;
    type Disk<'a>
        = PlayerFile
    where
        Self: 'a;

    fn save_of(&mut self, who: ToRead<'_>) -> io::Result<Option<Vec<u8>>> {
        let who = who.of();
        self.files.available(who)?;
        there(fs::read(self.files.place(who).name))
    }

    fn new_save(&mut self, who: &FileName, _: Apart) -> PlayerFile {
        if !self.files.is_crash && self.files.changing.takes_receipt(who) {
            let save = collection::Receipt::for_player(&self.files.lib, who);
            return PlayerFile(Some(Writing::Collecting(save)));
        }
        PlayerFile::ordinary(
            self.files
                .changing
                .may_save(who)
                .then(|| self.files.place(who)),
        )
    }

    fn write_corpse_transfer(
        &mut self,
        order: transfer::Request<'_>,
    ) -> transfer::ResultOf<io::Error> {
        if !self.coordinated() {
            return transfer::ResultOf::Unsupported;
        }
        self.files
            .keep_corpse_transfer(self.now, CopyJob::Save(order))
    }

    fn retire_corpse_transfer(&mut self, due: transfer::Cleanup) -> transfer::Readiness<io::Error> {
        use transfer::{Readiness, ResultOf};

        if !self.coordinated() {
            return Readiness::Changed;
        }
        match self
            .files
            .keep_corpse_transfer(self.now, CopyJob::Retire(due))
        {
            ResultOf::Settled => Readiness::Clear,
            ResultOf::Owed => Readiness::Due,
            ResultOf::Previous(why) | ResultOf::Interrupted(why) => Readiness::Failed(why),
            ResultOf::Unsupported => Readiness::Changed,
        }
    }

    fn saved_equipment(&mut self, who: &FileName, save: &game::player::ToWrite) {
        let written = self.files.write_equipment_list(who, save);
        self.files
            .recorded(self.now, LISTS, written.map_err(AppendError::Write));
    }

    fn pending_save() -> Self::Error {
        held()
    }

    fn delete_save(&mut self, gone: ToDelete) -> io::Result<()> {
        let name = gone.of();
        self.files.available(name)?;
        // What a save that was cut short has left goes first: `tw` makes it the save when there is none.
        remove(&self.files.place(name).new)?;
        let unlink = |file: String| remove(&self.files.lib.join(&file)).map(|was| (file, was));
        self.copy = Some(unlink(god_file(name))?);
        self.save = Some(unlink(player_file(name))?);
        self.files.discard_list(name)
    }

    fn remove_corpse(&mut self, _: &Stale) -> io::Result<()> {
        let place = self.corpse_place().ok_or_else(held)?;
        let done = remove(&place.name).map(drop);
        if let Err(why) = &done {
            let line = format!("{CORPSE} cannot be removed, and has what somebody took: {why}");
            log(self.now, line.as_bytes());
        }
        done
    }
}

impl Corpses for OfPlayers<'_> {
    fn coordinated(&self) -> bool {
        true
    }

    fn corpse(&mut self) -> io::Result<Option<Vec<u8>>> {
        let place = self.corpse_place().ok_or_else(held)?;
        there(fs::read(place.name))
    }

    fn new_corpse(&mut self) -> PlayerFile {
        PlayerFile::ordinary(self.corpse_place())
    }
}

impl OfPlayers<'_> {
    /// An ordinary read, write or removal cannot get ahead of a receipt.
    /// A panic save never changes the primary copy.
    fn corpse_place(&self) -> Option<Place> {
        (!self.files.is_crash && !self.files.has_reservation()).then(|| self.files.place_of(CORPSE))
    }

    /// What DelChar announces, keeping the result of each actual unlink.
    pub fn removed(self, has_copy: bool) -> Vec<(String, bool)> {
        let copy = self.copy.filter(|_| has_copy);
        copy.into_iter().chain(self.save).collect()
    }

    /// `make_mail_filename`
    fn name(&self, to: &FileName) -> PathBuf {
        self.files.lib.join(mail::file_name(to))
    }
}

impl Letters for OfPlayers<'_> {
    fn read(&mut self, to: &FileName) -> io::Result<Option<Vec<u8>>> {
        self.files.available(to)?;
        there(fs::read(self.name(to)))
    }

    fn disk(&mut self, to: &FileName, _: Apart) -> PlayerFile {
        PlayerFile::ordinary(
            self.files
                .changing
                .available(to)
                .then(|| Place::ordinary(self.name(to))),
        )
    }

    fn delete(&mut self, letters: Done) -> io::Result<()> {
        self.files.available(letters.of())?;
        remove(&self.name(letters.of())).map(drop)
    }
}

/// A line that cannot be written is lost, as in the C++ server: a full disk is no reason to end the
/// game.
pub fn log(now: UnixTime, text: &[u8]) {
    write_log(&machine::ctime(now.0), text);
}

/// A signal goes into the file with the real second as its timestamp.
pub(crate) fn log_signal(now: UnixTime, text: &[u8]) {
    write_log(format!("@{}", now.0).as_bytes(), text);
}

fn write_log(when: &[u8], text: &[u8]) {
    let line = [when, b" :: ", text, b"\n"].concat();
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
