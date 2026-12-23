//! `tw check-saves`: walk player save files and check that each one parses, field by
//! field, to exactly the offsets its header records.
//!
//! The layout is version 33 as written by `write_player`, `putobjects` and
//! `putaliases` in src/db.player.c, with the 32-bit little-endian fields of the
//! machines that wrote the existing saves:
//!
//! ```text
//! header   dword magic 0x1badc0de, dword version, dword offsets of the
//!          player, objects and aliases sections
//! player   see `player` below
//! objects  word count, then that many objects
//! aliases  byte count, then that many (pattern, alias) string pairs, then end of file
//! ```
//!
//! byte = u8, word = 16 bits, dword = 32 bits, string = byte length + bytes,
//! sstring = byte length (255 = a word length follows) + bytes.
//!
//! Save files hold password hashes and players' hostnames. The parser skips over
//! every field without keeping it, and output names files and statuses only.

use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::error::{Context, Error, Result};
use crate::repo;

const MAGIC: i32 = 0x1bad_c0de;
const VERSION: i32 = 33;
const HEADER_LEN: usize = 20;
/// Saves are a few KB; anything far bigger is not one, and is not read into memory.
pub(crate) const MAX_SAVE_LEN: u64 = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Player,
    Objects,
    Aliases,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    ShortHeader,
    BadMagic,
    /// Written with 8-byte fields by a server built where C `long` is 64 bits.
    WideFields,
    Version(i32),
    /// A header offset is negative.
    BadOffset,
    /// A header offset is past the end of the file: the file was cut short.
    Truncated {
        needs: usize,
        has: usize,
    },
    /// A field or length runs past the end of the file.
    RanOffEnd(Section),
    /// The section parsed cleanly but stopped short of, or ran past, where the next begins.
    Misaligned {
        section: Section,
        ends_at: usize,
        next_at: usize,
    },
    Trailing(usize),
    TooLarge(u64),
    Unreadable(io::ErrorKind),
}

impl fmt::Display for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Section::Player => "player",
            Section::Objects => "objects",
            Section::Aliases => "aliases",
        })
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::ShortHeader => write!(f, "shorter than the {HEADER_LEN}-byte header"),
            Problem::BadMagic => write!(f, "not a save file (wrong magic number)"),
            Problem::WideFields => write!(
                f,
                "written with 64-bit fields (a server built with 8-byte longs); saves use 32-bit fields"
            ),
            Problem::Version(v) => write!(f, "save version {v}; only version {VERSION} is checked"),
            Problem::BadOffset => write!(f, "negative section offset in the header"),
            Problem::Truncated { needs, has } => write!(
                f,
                "truncated: the header places a section at byte {needs}, but the file has {has} bytes"
            ),
            Problem::RanOffEnd(s) => write!(f, "{s} section runs past the end of the file"),
            Problem::Misaligned {
                section,
                ends_at,
                next_at,
            } => write!(
                f,
                "{section} section ends at byte {ends_at}, but the header says the next starts at {next_at}"
            ),
            Problem::Trailing(n) => write!(f, "{n} unexpected bytes after the aliases"),
            Problem::TooLarge(n) => write!(f, "{n} bytes is too large to be a save"),
            Problem::Unreadable(kind) => write!(f, "can't read: {kind}"),
        }
    }
}

struct RanOffEnd;

/// Where some of the player section's fields start, as offsets into the file, for
/// `tw make-god` and `tw set-password` to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    /// The password hash: a string, so its length byte comes first.
    pub password: usize,
    /// `player.trust`, a byte.
    pub trust: usize,
    /// `player.godinfo.position`, a dword.
    pub god_position: usize,
    /// `player.godinfo.cmdset`, a dword.
    pub god_commands: usize,
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn skip(&mut self, n: usize) -> std::result::Result<(), RanOffEnd> {
        match self.pos.checked_add(n) {
            Some(end) if end <= self.bytes.len() => {
                self.pos = end;
                Ok(())
            }
            _ => Err(RanOffEnd),
        }
    }

    fn take<const N: usize>(&mut self) -> std::result::Result<[u8; N], RanOffEnd> {
        let start = self.pos;
        self.skip(N)?;
        Ok(self.bytes[start..self.pos].try_into().expect("N bytes"))
    }

    fn byte(&mut self) -> std::result::Result<u8, RanOffEnd> {
        Ok(self.take::<1>()?[0])
    }

    fn word(&mut self) -> std::result::Result<u16, RanOffEnd> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    fn dword(&mut self) -> std::result::Result<i32, RanOffEnd> {
        Ok(i32::from_le_bytes(self.take()?))
    }

    /// Skip fields given as a pattern: `b` byte, `w` word, `d` dword,
    /// `s` string, `S` sstring.
    fn fields(&mut self, pattern: &str) -> std::result::Result<(), RanOffEnd> {
        for field in pattern.bytes() {
            match field {
                b'b' => self.skip(1)?,
                b'w' => self.skip(2)?,
                b'd' => self.skip(4)?,
                b's' => {
                    let len = self.byte()?;
                    self.skip(len.into())?;
                }
                b'S' => {
                    let len = match self.byte()? {
                        255 => self.word()?,
                        len => len.into(),
                    };
                    self.skip(len.into())?;
                }
                other => unreachable!("unknown field pattern {:?}", other as char),
            }
        }
        Ok(())
    }
}

/// The player section, in the order `write_player` writes it.
fn player(r: &mut Reader) -> std::result::Result<Fields, RanOffEnd> {
    let tongues = r.dword()?; // MAX_TONGUE + 1, then that many bytes
    r.skip(usize::try_from(tongues).map_err(|_| RanOffEnd)?)?;
    r.fields("d")?; // rent_cost
    r.fields("SSSS")?; // name, short_descr, description, title
    let password = r.pos;
    r.fields("s")?; // pwd
    r.fields("ddddd")?; // birth, played, logon, home, in_room
    r.fields("bbbw")?; // weight, height, sex, clss
    r.skip(16 + 16)?; // level[MAX_CLASS], max_level[MAX_CLASS]
    r.fields("w")?; // race
    r.fields("bbbbbbb")?; // str, str_add, intel, wis, dex, con, cha
    r.fields("wwddwwwdddwwddd")?; // putpoints
    r.fields("dbdb")?; // alignment, spells_to_learn, flags, invis_level
    let trust = r.pos;
    r.fields("b")?; // trust
    let skills = r.word()?; // putskills: count, then (learned, recognise) pairs
    r.skip(2 * usize::from(skills))?;
    r.fields("wwwww")?; // apply_saving_throw[5]
    r.fields("bbb")?; // conditions[3]
    while r.byte()? != 0 {
        r.fields("wwdbd")?; // putaffects: type, duration, modifier, location, bitvector
    }
    r.fields("bsswsbbds")?; // pmask, poofin, poofout, delete_flag, prompt, guild,
    //                         guild level, channels, hostname
    if r.byte()? != 0 {
        r.fields("bbd")?; // res_info: clss, level, exp
    }
    r.fields("wbbdbbb")?; // wimpy, mother, father, upbringing, age12..14
    r.fields("ddd")?; // guildinfo x3
    let god_position = r.pos;
    r.fields("d")?; // godinfo.position
    let god_commands = r.pos;
    r.fields("d")?; // godinfo.cmdset
    r.fields("ddddd")?; // log_flags, pkillinfo x3, hpsystem
    r.fields("w")?; // drop_count
    Ok(Fields {
        password,
        trust,
        god_position,
        god_commands,
    })
}

/// The fields of an object before its strings: virtual number, type_flag, and 13 dwords.
pub(crate) const OBJECT_FIXED: usize = 3 + 13 * 4;
/// Position, owner and own id: where the object was, which `putobject` numbers as it writes.
pub(crate) const OBJECT_PLACE: usize = 6;

/// One object as `putobject` writes it. Returns where its [`OBJECT_PLACE`] fields start.
fn object(r: &mut Reader) -> std::result::Result<usize, RanOffEnd> {
    r.fields("wb")?; // virtual number, type_flag
    r.fields("ddddddddddddd")?; // wear_flags, value[4], extra_flags, weight, timer,
    //                             cost_per_day, level, durability, encumbrance, no_loot
    r.fields("SSSS")?; // name, short, description, action description
    let place = r.pos;
    r.fields("www")?; // position, owner, own id
    r.fields("wdwdwdwdwd")?; // affected[MAX_OBJ_AFFECT]: location, modifier
    Ok(place)
}

/// `putobjects`: a count, then each object as `putobject` writes it.
fn objects(r: &mut Reader) -> std::result::Result<(), RanOffEnd> {
    for _ in 0..r.word()? {
        object(r)?;
    }
    Ok(())
}

/// The `n`th string of an object (0 is its name, 1 its short description), if `object` holds it.
pub(crate) fn object_string(object: &[u8], n: usize) -> Option<&[u8]> {
    let mut r = Reader {
        bytes: object,
        pos: 0,
    };
    r.skip(OBJECT_FIXED).ok()?;
    for _ in 0..n {
        r.fields("S").ok()?;
    }
    let len = match r.byte().ok()? {
        255 => r.word().ok()?,
        len => len.into(),
    };
    object.get(r.pos..r.pos + usize::from(len))
}

/// Where the place fields of an object start: after its strings, at an offset into `object`.
/// `None` if `object` ends before its strings do.
pub(crate) fn object_place(object: &[u8]) -> Option<usize> {
    let mut r = Reader {
        bytes: object,
        pos: 0,
    };
    r.skip(OBJECT_FIXED).ok()?;
    r.fields("SSSS").ok()?;
    Some(r.pos)
}

/// `putaliases`: a count, then (pattern, alias) string pairs.
fn aliases(r: &mut Reader) -> std::result::Result<(), RanOffEnd> {
    for _ in 0..r.byte()? {
        r.fields("ss")?;
    }
    Ok(())
}

pub fn check(bytes: &[u8]) -> std::result::Result<(), Problem> {
    locate(bytes).map(|_| ())
}

/// [`check`], and say where the player section's [`Fields`] are.
pub fn locate(bytes: &[u8]) -> std::result::Result<Fields, Problem> {
    let mut r = Reader { bytes, pos: 0 };
    let mut header = || -> std::result::Result<[i32; 5], RanOffEnd> {
        Ok([r.dword()?, r.dword()?, r.dword()?, r.dword()?, r.dword()?])
    };
    let [magic, version, player_at, objects_at, aliases_at] =
        header().map_err(|_| Problem::ShortHeader)?;
    if magic != MAGIC {
        return Err(Problem::BadMagic);
    }
    // Read as 32-bit, a 64-bit save's magic has a zero high half where the version
    // should be, followed by the real version.
    if version == 0 && bytes.get(8..12) == Some(&VERSION.to_le_bytes()) {
        return Err(Problem::WideFields);
    }
    if version != VERSION {
        return Err(Problem::Version(version));
    }
    let offset = |v: i32| match usize::try_from(v) {
        Ok(o) if o <= bytes.len() => Ok(o),
        Ok(o) => Err(Problem::Truncated {
            needs: o,
            has: bytes.len(),
        }),
        Err(_) => Err(Problem::BadOffset),
    };
    let (player_at, objects_at, aliases_at) =
        (offset(player_at)?, offset(objects_at)?, offset(aliases_at)?);

    let ran_off = |section| move |_: RanOffEnd| Problem::RanOffEnd(section);
    let ends = |section, ends_at, next_at| {
        if ends_at == next_at {
            return Ok(());
        }
        Err(Problem::Misaligned {
            section,
            ends_at,
            next_at,
        })
    };
    r.pos = player_at;
    let fields = player(&mut r).map_err(ran_off(Section::Player))?;
    ends(Section::Player, r.pos, objects_at)?;
    objects(&mut r).map_err(ran_off(Section::Objects))?;
    ends(Section::Objects, r.pos, aliases_at)?;
    aliases(&mut r).map_err(ran_off(Section::Aliases))?;
    match bytes.len() - r.pos {
        0 => Ok(fields),
        extra => Err(Problem::Trailing(extra)),
    }
}

/// A save that was cut off at the end and nothing else: its header is right, its player
/// section is exact, every object and alias before the cut reads, and the file ends inside
/// the objects or the aliases. Offsets are into the file.
#[derive(Debug, PartialEq, Eq)]
pub struct CutOff {
    /// Where the objects start. Everything before is kept as it is, header and player section.
    pub objects_at: usize,
    /// The objects that are whole: all of them if the cut is after the objects.
    pub objects: Vec<Range<usize>>,
    pub at: CutAt,
}

/// Where a save was cut off.
#[derive(Debug, PartialEq, Eq)]
pub enum CutAt {
    /// Before the number of objects, and so before the aliases too.
    ObjectCount,
    /// In the objects, of which the file gives `count`. `partial` is the object that the cut
    /// went through, from its start to the end of the file: none if the cut fell between two.
    Objects {
        count: u16,
        partial: Option<Range<usize>>,
    },
    /// After the last object, before the number of aliases.
    AliasCount,
    /// In the aliases, of which the file gives `count`. The `whole` ones are each a (pattern,
    /// alias) pair.
    Aliases { count: u8, whole: Vec<Range<usize>> },
}

/// Whether `bytes` is a save that was cut off and nothing else; see [`CutOff`].
pub fn cut_off(bytes: &[u8]) -> Option<CutOff> {
    let header: Vec<i32> = (0..5)
        .map(|i| {
            bytes
                .get(4 * i..4 * i + 4)
                .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
        })
        .collect::<Option<_>>()?;
    if header[0] != MAGIC || header[1] != VERSION {
        return None;
    }
    let at = |v: i32| usize::try_from(v).ok();
    let (player_at, objects_at, aliases_at) = (at(header[2])?, at(header[3])?, at(header[4])?);
    let len = bytes.len();
    if !(HEADER_LEN <= player_at && player_at <= objects_at && objects_at <= len) {
        return None;
    }
    if objects_at > aliases_at {
        return None;
    }
    let mut r = Reader {
        bytes,
        pos: player_at,
    };
    player(&mut r).ok()?;
    if r.pos != objects_at {
        return None;
    }

    let cut = |objects, at| {
        Some(CutOff {
            objects_at,
            objects,
            at,
        })
    };
    let Ok(count) = r.word() else {
        // Before the number of objects: the header must place the aliases after the cut.
        return if aliases_at > len {
            cut(Vec::new(), CutAt::ObjectCount)
        } else {
            None
        };
    };
    let mut objects = Vec::new();
    for _ in 0..count {
        let start = r.pos;
        if object(&mut r).is_err() {
            // The cut is in the objects. The header must place the aliases after them.
            if aliases_at <= len {
                return None;
            }
            let partial = (start < len).then_some(start..len);
            return cut(objects, CutAt::Objects { count, partial });
        }
        objects.push(start..r.pos);
    }
    // Every object is whole: the cut is in the aliases, which start where they end.
    if r.pos != aliases_at || aliases_at > len {
        return None;
    }
    let Ok(count) = r.byte() else {
        return cut(objects, CutAt::AliasCount);
    };
    let mut whole = Vec::new();
    for _ in 0..count {
        let start = r.pos;
        if r.fields("ss").is_err() {
            return cut(objects, CutAt::Aliases { count, whole });
        }
        whole.push(start..r.pos);
    }
    // Complete, so not cut off: exact, or with bytes after the aliases.
    None
}

fn check_file(path: &Path) -> std::result::Result<(), Problem> {
    let len = fs::metadata(path)
        .map_err(|e| Problem::Unreadable(e.kind()))?
        .len();
    if len > MAX_SAVE_LEN {
        return Err(Problem::TooLarge(len));
    }
    check(&fs::read(path).map_err(|e| Problem::Unreadable(e.kind()))?)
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
    use super::*;

    /// Writes a synthetic save the way src/db.player.c does.
    #[derive(Default)]
    pub(crate) struct Save(pub(crate) Vec<u8>);

    impl Save {
        pub(crate) fn b(&mut self, v: u8) -> &mut Self {
            self.0.push(v);
            self
        }
        pub(crate) fn w(&mut self, v: u16) -> &mut Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub(crate) fn d(&mut self, v: i32) -> &mut Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub(crate) fn s(&mut self, v: &str) -> &mut Self {
            self.b(v.len() as u8);
            self.0.extend(v.as_bytes());
            self
        }
        fn ss(&mut self, v: &str) -> &mut Self {
            if v.len() >= 255 {
                self.b(255).w(v.len() as u16);
            } else {
                self.b(v.len() as u8);
            }
            self.0.extend(v.as_bytes());
            self
        }
        fn n(&mut self, count: usize, v: u8) -> &mut Self {
            self.0.extend(std::iter::repeat_n(v, count));
            self
        }
        pub(crate) fn patch(&mut self, at: usize, v: usize) {
            self.0[at..at + 4].copy_from_slice(&(v as i32).to_le_bytes());
        }
    }

    pub(crate) fn player(s: &mut Save, description: &str) {
        s.d(21).n(21, 0).d(0); // tongues, talks, rent
        s.ss("Tester")
            .ss("tester")
            .ss(description)
            .ss(" the tester");
        s.s("xxpasswordhash"); // stand-in for the crypt() hash
        s.d(1_100_000_000).d(3600).d(1_100_003_600).d(3001).d(3001);
        s.b(150).b(70).b(1).w(1);
        s.n(16, 5).n(16, 5).w(2);
        s.n(7, 13);
        s.w(100).w(100).d(50).d(50).w(80).w(80).w(10);
        s.d(1000).d(0).d(2000).w(1).w(1).d(0).d(0).d(0);
        s.d(0).b(3).d(0).b(0).b(0);
        s.w(3).n(6, 40); // three skills
        s.n(10, 0).n(3, 24);
        s.b(1).w(17).w(24).d(-2).b(5).d(0).b(0); // one affect, then the end marker
        s.b(0).s("poofs in").s("").w(0).s("> ").b(0).b(0).d(-1);
        s.s("host.example"); // stand-in hostname
        s.b(1).b(2).b(5).d(1234); // res_info valid
        s.w(10).b(0).b(0).d(0).n(3, 0).n(40, 0).w(0);
    }

    /// An object made from the game's object `vnum`, at `position` (-1 if not worn), inside
    /// the object numbered `owner` (0 for none), numbered `ident`.
    pub(crate) fn object(s: &mut Save, vnum: u16, short: &str, place: (i16, i16, i16)) {
        let (position, owner, ident) = place;
        s.w(vnum).b(5);
        for v in 0..13 {
            s.d(v);
        }
        s.ss("sword").ss(short).ss("A sword lies here.").ss("");
        s.w(position as u16).w(owner as u16).w(ident as u16);
        for a in 0..5 {
            s.w(a).d(i32::from(a) * 3);
        }
    }

    /// A complete, exact save; other modules' tests use it too.
    pub(crate) fn save(description: &str) -> Vec<u8> {
        let mut s = Save::default();
        s.d(MAGIC).d(VERSION).d(0).d(0).d(0);
        let player_at = s.0.len();
        player(&mut s, description);
        let objects_at = s.0.len();
        s.w(2);
        object(&mut s, 3010, "a short sword", (16, 0, 1));
        object(&mut s, 3010, "a long sword", (16, 0, 1));
        let aliases_at = s.0.len();
        s.b(2).s("k").s("kill").s("l").s("look");
        s.patch(8, player_at);
        s.patch(12, objects_at);
        s.patch(16, aliases_at);
        s.0
    }

    #[test]
    fn synthetic_save_is_exact() {
        assert_eq!(check(&save("A tester stands here.")), Ok(()));
    }

    #[test]
    fn long_sstring_uses_word_length() {
        assert_eq!(check(&save(&"x".repeat(300))), Ok(()));
    }

    #[test]
    fn every_truncation_is_bad_and_none_panic() {
        let good = save("A tester stands here.");
        for len in 0..good.len() {
            let result = check(&good[..len]);
            assert!(result.is_err(), "truncated to {len} bytes passed");
        }
        assert_eq!(check(&good[..10]), Err(Problem::ShortHeader));
        // The header's aliases offset still fits, so this reads as running off the end.
        let cut = good.len() - 3;
        assert_eq!(
            check(&good[..cut]),
            Err(Problem::RanOffEnd(Section::Aliases))
        );
    }

    #[test]
    fn header_and_layout_errors() {
        let good = save("A tester stands here.");

        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(check(&trailing), Err(Problem::Trailing(1)));

        let mut magic = good.clone();
        magic[0] ^= 1;
        assert_eq!(check(&magic), Err(Problem::BadMagic));

        let mut version = good.clone();
        version[4..8].copy_from_slice(&32i32.to_le_bytes());
        assert_eq!(check(&version), Err(Problem::Version(32)));

        let mut wide = Vec::new();
        for field in [MAGIC, VERSION, 40, 900, 1000] {
            wide.extend(i64::from(field).to_le_bytes());
        }
        assert_eq!(check(&wide), Err(Problem::WideFields));

        let mut far = good.clone();
        far[16..20].copy_from_slice(&i32::MAX.to_le_bytes());
        assert_eq!(
            check(&far),
            Err(Problem::Truncated {
                needs: i32::MAX as usize,
                has: good.len()
            })
        );

        let mut negative = good.clone();
        negative[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        assert_eq!(check(&negative), Err(Problem::BadOffset));

        let mut shifted = good.clone();
        let objects_at = i32::from_le_bytes(good[12..16].try_into().unwrap());
        shifted[12..16].copy_from_slice(&(objects_at + 1).to_le_bytes());
        assert!(matches!(
            check(&shifted),
            Err(Problem::Misaligned {
                section: Section::Player,
                ..
            })
        ));
    }

    #[test]
    fn corrupted_bytes_never_panic() {
        let good = save("A tester stands here.");
        for at in 0..good.len() {
            for v in [0x00, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = v;
                let _ = check(&bad);
            }
        }
        // And arbitrary data behind a valid header.
        let mut seed = 0x2545_f491_u32;
        for _ in 0..2000 {
            let mut junk = good[..20].to_vec();
            let len = (seed % 600) as usize;
            for _ in 0..len {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                junk.push(seed as u8);
            }
            let _ = check(&junk);
        }
    }
}
