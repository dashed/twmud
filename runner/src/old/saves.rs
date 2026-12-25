//! What `tw check-saves` was before `savefile`, only for the comparison with it: walk player save files and check that each one parses, field by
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
use std::io;
use std::ops::Range;

const MAGIC: i32 = 0x1bad_c0de;
const VERSION: i32 = 33;
const HEADER_LEN: usize = 20;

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
