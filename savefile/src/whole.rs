//! Whether a file is one whole save, and what is whole of one that ends too early: for `tw`, which looks
//! at every save before a server starts, and mends those that were cut off.
//!
//! [`read`] takes more, as the C++ server does: the parts may be anywhere in the file, with something
//! else between them, or one over the other. No server writes such a file.

use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass};
use super::read::{Reader, Stretch, header, read};
use super::record::Place;
use super::write::Writer;
use super::{Item, Items, LONGEST, Save};

/// Whole fields of a character, even if a later part of the file cannot be read. An item
/// that could only be started is absent. Each list has a place of its own.
pub struct Seen<'a> {
    pub character: &'a super::Character,
    pub items: std::iter::Take<super::InOrder<'a>>,
    pub item_error: Option<Damage>,
    pub alias_error: Option<Damage>,
}

/// For a report when `read` failed. Nothing here can be written back in place of the file.
///
/// # Errors
///
/// Not even the part for the character was whole.
pub fn inspect(file: &[u8], visit: impl FnOnce(Seen<'_>)) -> Result<(), Damage> {
    let mut from = Reader::new(file);
    if file.len() > LONGEST {
        return Err(from.damage(Problem::TooLong));
    }
    let header = header(&mut from)?;
    let mut character = super::Character::default();
    from.section(Section::Character, header.character, &mut character)?;
    let mut items = Items::default();
    let item_error = from.section(Section::Items, header.items, &mut items).err();
    let whole = item_error.map_or(items.len(), |stop| stop.at.nth.unwrap_or_default());
    let mut aliases = super::Aliases::default();
    let alias_error = from
        .section(Section::Aliases, header.aliases, &mut aliases)
        .err();
    visit(Seen {
        character: &character,
        items: items.iter().take(whole),
        item_error,
        alias_error,
    });
    Ok(())
}

/// Why a file is not one whole save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// No server can read it.
    Damaged(Damage),
    /// The header says that a part begins there, and the file has fewer bytes.
    Short { begins: usize, has: usize },
    /// This part ends somewhere else than the next one begins.
    Apart {
        section: Section,
        ends: usize,
        next: usize,
    },
    /// The file says that it has more items or aliases than a save can have. No server reads the rest.
    TooMany(Note),
    /// So many bytes come after the last alias.
    Longer { bytes: usize },
}

impl From<Damage> for Broken {
    fn from(damage: Damage) -> Broken {
        Broken::Damaged(damage)
    }
}

/// As [`read`], but only for a file whose parts follow one another up to its end.
pub fn read_whole(file: &[u8]) -> Result<(Save, Vec<Note>), Broken> {
    let mut from = Reader::new(file);
    if file.len() > LONGEST {
        return Err(from.damage(Problem::TooLong).into());
    }
    let header = header(&mut from)?;
    for begins in [header.character, header.items, header.aliases] {
        let begins = begins as usize; // Not below 0.
        if begins > file.len() {
            let has = file.len();
            return Err(Broken::Short { begins, has });
        }
    }
    let mut save = Save::default();
    let character = from.section(Section::Character, header.character, &mut save.character)?;
    meets(character, header.items)?;
    let items = list(&mut from, Section::Items, header.items, &mut save.items)?;
    meets(items, header.aliases)?;
    let aliases = &mut save.aliases;
    let aliases = list(&mut from, Section::Aliases, header.aliases, aliases)?;
    if aliases.end < file.len() {
        let bytes = file.len() - aliases.end;
        return Err(Broken::Longer { bytes });
    }
    // Once more, for all that there is to say of it.
    Ok(read(file)?)
}

/// Reads a part that is a list, if all that the file says of it can be read.
fn list(
    from: &mut Reader,
    section: Section,
    offset: i32,
    part: &mut impl Part,
) -> Result<Stretch, Broken> {
    let before = from.notes.len();
    let read = from.section(section, offset, part)?;
    let too_many = |note: &&Note| matches!(note.change, Change::LeftOut { .. });
    match from.notes[before..].iter().find(too_many) {
        Some(note) => Err(Broken::TooMany(*note)),
        None => Ok(read),
    }
}

fn meets(part: Stretch, next: i32) -> Result<(), Broken> {
    let next = next as usize; // Not below 0.
    if part.end == next {
        return Ok(());
    }
    let (section, ends) = (part.section, part.end);
    Err(Broken::Apart {
        section,
        ends,
        next,
    })
}

/// A save that ends too early, and is as it should be up to there: the header is right, and the character
/// is whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutOff<'a> {
    /// All that is whole of it. An item that is in another one is so here, too.
    pub save: Save,
    /// What of that is not as the file has it.
    pub notes: Vec<Note>,
    pub at: CutAt<'a>,
}

/// Where a save ends too early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CutAt<'a> {
    /// Before the number of its items.
    BeforeItems,
    /// In its items, of which it had so many. The next one may have begun.
    InItems {
        were: usize,
        begun: Option<Begun<'a>>,
    },
    /// After its items, before the number of its aliases.
    BeforeAliases,
    /// In its aliases, of which it had so many.
    InAliases { were: usize, whole: usize },
}

/// What of a file is a save that was cut off at the end, if it is one and nothing else is wrong.
pub fn cut_off(file: &[u8]) -> Option<CutOff<'_>> {
    if file.len() > LONGEST {
        return None;
    }
    let mut from = Reader::new(file);
    let header = header(&mut from).ok()?;
    let after_header = from.here().offset;
    let mut save = Save::default();
    let character = from.section(Section::Character, header.character, &mut save.character);
    let character = character.ok()?;
    if character.start < after_header || meets(character, header.items).is_err() {
        return None;
    }
    let items = list(&mut from, Section::Items, header.items, &mut save.items);
    let at = match items {
        Err(Broken::Damaged(stop)) if header.aliases as usize > file.len() => {
            in_items(file, header.items, stop, &mut save.items)
        }
        Ok(items) if meets(items, header.aliases).is_ok() => {
            let aliases = &mut save.aliases;
            let aliases = list(&mut from, Section::Aliases, header.aliases, aliases);
            let Err(Broken::Damaged(stop)) = aliases else {
                return None;
            };
            match stop.at.nth {
                None => CutAt::BeforeAliases,
                Some(whole) => {
                    let were = usize::from(file[header.aliases as usize]);
                    CutAt::InAliases { were, whole }
                }
            }
        }
        _ => return None,
    };
    let mut notes = from.notes;
    if let CutAt::InItems {
        begun: Some(begun), ..
    } = &at
    {
        let begins = file.len() - begun.len();
        notes.retain(|note| note.at.offset < begins);
    }
    Some(CutOff { save, notes, at })
}

/// The reader stopped in the items, which begin at `offset`, and the last of `items` is only begun.
fn in_items<'a>(file: &'a [u8], offset: i32, stop: Damage, items: &mut Items) -> CutAt<'a> {
    let Some(whole) = stop.at.nth else {
        return CutAt::BeforeItems;
    };
    let mut kept = Items::default();
    for (_, holder, item) in items.iter().take(whole) {
        // It is there: only one before it can be its holder.
        let _index = kept.add(holder, item.clone());
    }
    *items = kept;
    let mut from = Reader::new(file);
    from.at = At::start(Section::Items, offset as usize);
    let mut were = 0_i16;
    let mut so_far = were.pass(&mut from);
    for _ in 0..whole {
        let next = Item::default().pass_with(&mut Place::default(), &mut from);
        so_far = so_far.and(next.map(|_| ()));
    }
    debug_assert_eq!(so_far, Ok(()), "they were read before");
    let begun = &file[from.here().offset..];
    CutAt::InItems {
        were: were as usize, // Not below 0, or the reader reads none.
        begun: (!begun.is_empty()).then_some(Begun(begun)),
    }
}

/// The first bytes of an item, up to where the file ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Begun<'a>(&'a [u8]);

/// The texts of players are nobody's business.
impl std::fmt::Debug for Begun<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({} bytes)", self.0.len())
    }
}

impl Begun<'_> {
    /// So many bytes come before the texts of an item: its number, its kind and 13 more numbers.
    pub const NUMBERS: usize = 2 + 1 + 13 * 4;
    /// So many are between its texts and its effects: its [`Place`].
    const PLACE: usize = 3 * 2;

    /// How many bytes there are, at least 1.
    #[expect(clippy::len_without_is_empty, reason = "it has begun")]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether this item begins so. Where the one was that was cut off means nothing.
    pub fn may_be(&self, item: &Item) -> bool {
        let mut item = item.clone();
        let (mut all, mut last) = (Writer::default(), Writer::default());
        let written = item.pass_with(&mut Place::default(), &mut all);
        if written.is_err() || item.effects.pass(&mut last).is_err() {
            return false;
        }
        let place = all.file.len() - last.file.len() - Begun::PLACE;
        let (before, after) = self.0.split_at(place.min(self.0.len()));
        let after = after.get(Begun::PLACE..).unwrap_or_default();
        all.file[..place].starts_with(before) && last.file.starts_with(after)
    }
}
