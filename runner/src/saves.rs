//! The saves of characters, for `tw`: `tw check-saves`, and the one way in which `tw` reads and writes
//! them, a [`Whole`] one. [`savefile`] knows the format, for `tw` as for the server in Rust.
//!
//! The C++ server takes more than `tw` does, such as a file with something behind its last alias. No
//! server writes such a file, so `tw` calls it damaged, and says so before a server starts.
//!
//! Save files hold password hashes and players' hostnames. What is printed here names files, places in
//! them and what is wrong there, never what a player has written.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ::rules::install::Installed;
use machine::install::Place;
use savefile::{Broken, Damage, LONGEST, Note, Problem as Reason, Save, Section, TooLong, VERSION};

use crate::error::{Context, Error, Result};
use crate::repo;

/// One save, whole, with nothing else in its file. Nothing but this takes the place of a character's
/// file: a file that was read as such, or what the writer makes of a [`Save`], which every server reads.
///
/// ```compile_fail,E0451
/// use tw::saves::Whole;
///
/// let whole = Whole { save: Default::default(), bytes: Vec::new(), notes: Vec::new() };
/// ```
pub struct Whole {
    save: Save,
    bytes: Vec<u8>,
    notes: Vec<Note>,
}

impl Whole {
    /// These bytes, as they are.
    #[expect(
        clippy::disallowed_methods,
        reason = "it has the bytes as they were, and the notes"
    )]
    pub fn read(bytes: Vec<u8>) -> std::result::Result<Whole, Problem> {
        match savefile::read_whole(&bytes) {
            Ok((save, notes)) => Ok(Whole { save, bytes, notes }),
            Err(broken) => Err(Problem::of(broken, &bytes)),
        }
    }

    #[expect(clippy::disallowed_methods, reason = "no server runs meanwhile")]
    pub fn of(save: Save) -> std::result::Result<Whole, TooLong> {
        let bytes = savefile::write(&save)?;
        let notes = Vec::new();
        Ok(Whole { save, bytes, notes })
    }

    pub fn save(&self) -> &Save {
        &self.save
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// What the bytes have and [`Whole::save`] has not. No server keeps it either.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub(crate) fn replaces(&self, mut at: Place) -> io::Result<Installed> {
        at.install(&self.bytes)
    }
}

/// Why a file is not a save that `tw` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Broken(Broken),
    /// Written with 8-byte fields by a server built where C `long` is 64 bits.
    WideFields,
    TooLarge(u64),
    Unreadable(io::ErrorKind),
}

impl Problem {
    fn of(broken: Broken, file: &[u8]) -> Problem {
        // Read as 32-bit, a 64-bit save's magic has a zero high half where the version
        // should be, followed by the real version.
        let is_version_0 = matches!(
            broken,
            Broken::Damaged(Damage {
                problem: Reason::Version(0),
                ..
            })
        );
        if is_version_0 && file.get(8..12) == Some(&VERSION.to_le_bytes()) {
            return Problem::WideFields;
        }
        if file.len() > LONGEST {
            return Problem::TooLarge(file.len() as u64);
        }
        Problem::Broken(broken)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Broken(broken) => explain(broken, f),
            Problem::WideFields => f.write_str(
                "written with 64-bit fields (a server built with 8-byte longs); saves use 32-bit fields",
            ),
            Problem::TooLarge(n) => write!(f, "{n} bytes is too large to be a save"),
            Problem::Unreadable(kind) => write!(f, "can't read: {kind}"),
        }
    }
}

fn explain(broken: &Broken, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let section = |section| match section {
        Section::Header => "header",
        Section::Character => "player",
        Section::Items => "objects",
        Section::Aliases => "aliases",
    };
    match broken {
        Broken::Damaged(damage) => match (damage.at.section, damage.problem) {
            (_, Reason::NotASave) => f.write_str("not a save file (wrong magic number)"),
            (_, Reason::Version(v)) => {
                write!(f, "save version {v}; only version {VERSION} is checked")
            }
            (Section::Header, Reason::Ends) => f.write_str("shorter than the 20-byte header"),
            (Section::Header, Reason::BelowNone(_)) => {
                f.write_str("negative section offset in the header")
            }
            (part, Reason::Ends) => {
                write!(f, "{} section runs past the end of the file", section(part))
            }
            _ => write!(f, "{damage}"),
        },
        Broken::Short { begins, has } => write!(
            f,
            "truncated: the header places a section at byte {begins}, but the file has {has} bytes"
        ),
        Broken::Apart {
            section: part,
            ends,
            next,
        } => write!(
            f,
            "{} section ends at byte {ends}, but the header says the next starts at {next}",
            section(*part)
        ),
        Broken::TooMany(note) => write!(f, "{note}"),
        Broken::Longer { bytes } => write!(f, "{bytes} unexpected bytes after the aliases"),
    }
}

pub fn check(bytes: &[u8]) -> std::result::Result<(), Problem> {
    Whole::read(bytes.to_vec()).map(|_| ())
}

fn check_file(path: &Path) -> std::result::Result<(), Problem> {
    let unreadable = |e: io::Error| Problem::Unreadable(e.kind());
    let len = fs::metadata(path).map_err(unreadable)?.len();
    if len > LONGEST as u64 {
        return Err(Problem::TooLarge(len));
    }
    Whole::read(fs::read(path).map_err(unreadable)?).map(|_| ())
}

/// Every file under `dir`, sorted, skipping dotfiles such as Finder's `.DS_Store`.
fn save_files(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            save_files(&entry.path(), found)?;
        } else {
            found.push(entry.path());
        }
    }
    Ok(())
}

pub(crate) fn run(dirs: Vec<PathBuf>) -> Result<ExitCode> {
    let dirs = if dirs.is_empty() {
        let lib = repo::default_runtime_dir()?.join("lib");
        let defaults: Vec<_> = ["players.d", "gods.d"]
            .into_iter()
            .map(|d| lib.join(d))
            .filter(|d| d.is_dir())
            .collect();
        if defaults.is_empty() {
            return Err(Error::msg(format!(
                "{} has no players.d yet (run `tw serve` first), or name a directory: tw check-saves lib/players.d",
                lib.display()
            )));
        }
        defaults
    } else {
        dirs
    };

    let (mut total, mut bad) = (0, 0);
    for dir in &dirs {
        let mut files = Vec::new();
        save_files(dir, &mut files).context(format_args!("reading {}", dir.display()))?;
        let mut dir_bad = 0;
        for file in &files {
            if let Err(problem) = check_file(file) {
                let name = file.strip_prefix(dir).unwrap_or(file);
                println!("BAD   {}: {problem}", name.display());
                dir_bad += 1;
            }
        }
        println!(
            "{}: {} saves, {} exact, {} bad",
            dir.display(),
            files.len(),
            files.len() - dir_bad,
            dir_bad
        );
        total += files.len();
        bad += dir_bad;
    }

    Ok(if total == 0 {
        eprintln!("tw: no save files found");
        ExitCode::from(2)
    } else if bad > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use savefile::record::{Death, Effect, ItemEffect};
    use savefile::{Alias, Holder, Item, LongText, Private, ShortText, Slot};

    use super::*;

    pub(crate) fn item(number: u16, short: &str) -> Item {
        let text = |text: &str| LongText::new(text).unwrap();
        let effect = ItemEffect {
            applies_to: 1,
            modifier: 3,
        };
        Item {
            number,
            kind: 5,
            weight: 4,
            name: text("sword"),
            short_description: text(short),
            description: text("A sword lies here."),
            effects: std::array::from_fn(|_| effect.clone()),
            ..Item::default()
        }
    }

    pub(crate) fn add_alias(save: &mut Save, word: &str, line: &str) {
        let text = |text: &str| ShortText::new(text).unwrap();
        let alias = Alias::new(text(word), text(line)).unwrap();
        save.aliases.add(alias).unwrap();
    }

    pub(crate) fn worn(place: usize) -> Holder {
        Holder::Worn(Slot::from_number(place).unwrap())
    }

    /// With something in each part whose length can differ, two swords and two aliases.
    pub(crate) fn tester(description: &str) -> Save {
        let mut save = Save::default();
        let character = &mut save.character;
        character.names.name = LongText::new("Tester").unwrap();
        character.names.description = LongText::new(description).unwrap();
        character.password = Private(ShortText::new("xxpasswordhash").unwrap());
        character.effects.0.push(Effect::default());
        character.death = Some(Death::default());
        for (holder, short) in [(worn(16), "a short sword"), (worn(17), "a long sword")] {
            save.items.add(holder, item(3010, short)).unwrap();
        }
        add_alias(&mut save, "k", "kill");
        add_alias(&mut save, "l", "look");
        save
    }

    pub(crate) fn file(save: &Save) -> Vec<u8> {
        Whole::of(save.clone()).unwrap().bytes
    }

    /// With only so many of its first items and aliases.
    pub(crate) fn first(save: &Save, items: usize, aliases: usize) -> Save {
        let mut first = Save {
            character: save.character.clone(),
            ..Save::default()
        };
        for (_, holder, item) in save.items.iter().take(items) {
            first.items.add(holder, item.clone()).unwrap();
        }
        for alias in save.aliases.iter().take(aliases) {
            first.aliases.add(alias.clone()).unwrap();
        }
        first
    }

    /// Where its first items end in the file, and for none where they begin.
    pub(crate) fn end(save: &Save, items: usize) -> usize {
        file(&first(save, items, 0)).len() - 1
    }

    pub(crate) fn set(file: &mut [u8], at: usize, number: i32) {
        file[at..at + 4].copy_from_slice(&number.to_le_bytes());
    }

    /// What the owner reads of each of them. The numbers are the reader's own, which
    /// `conformance` compares with those of another one.
    #[test]
    fn a_problem_in_words() {
        let good = file(&tester("A tester stands here."));
        let len = good.len();
        assert_eq!(check(&good), Ok(()));
        let words = |file: &[u8]| check(file).unwrap_err().to_string();
        let with = |at, number| {
            let mut file = good.clone();
            set(&mut file, at, number);
            words(&file)
        };
        let number = |at: usize| i32::from_le_bytes(good[at..at + 4].try_into().unwrap());

        assert_eq!(words(&good[..10]), "shorter than the 20-byte header");
        assert_eq!(with(0, 1), "not a save file (wrong magic number)");
        assert_eq!(with(4, 32), "save version 32; only version 33 is checked");
        assert_eq!(with(8, -1), "negative section offset in the header");
        assert_eq!(
            with(16, i32::MAX),
            format!(
                "truncated: the header places a section at byte 2147483647, but the file has {len} \
                 bytes"
            )
        );
        let items_at = number(12);
        assert_eq!(
            with(12, items_at + 1),
            format!(
                "player section ends at byte {items_at}, but the header says the next starts at {}",
                items_at + 1
            )
        );
        assert_eq!(
            with(20, -1),
            "byte 20, character, tongues: -1 is less than none"
        );
        let mut many = good.clone();
        many[items_at as usize..][..2].copy_from_slice(&[0xff, 0xff]);
        assert_eq!(
            words(&many),
            format!("byte {items_at}, items, count: 65535 more than there can be are lost")
        );
        // The aliases begin where the header says, and are not all there.
        assert_eq!(
            words(&good[..len - 3]),
            "aliases section runs past the end of the file"
        );
        assert_eq!(
            words(&[&good[..], &[0]].concat()),
            "1 unexpected bytes after the aliases"
        );
        let mut wide = Vec::new();
        for field in [0x1bad_c0de, VERSION, 40, 900, 1000] {
            wide.extend(i64::from(field).to_le_bytes());
        }
        assert_eq!(
            words(&wide),
            "written with 64-bit fields (a server built with 8-byte longs); saves use 32-bit \
             fields"
        );
        let mut long = good.clone();
        long.resize(LONGEST + 1, 0);
        assert_eq!(words(&long), "16777217 bytes is too large to be a save");
    }
}
