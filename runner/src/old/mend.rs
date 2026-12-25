//! Mend a save that was cut off at the end, as `k/krin` and `m/maxx` in the repository's
//! `lib/players.d` are: see [`saves::cut_off`]. Recovery does this before each start; see
//! step 4 of `recover_saves`.
//!
//! The mended save has the player section of the damaged one, byte for byte, the password
//! included, and every object that is whole, unchanged. The object that the cut went through
//! is kept only if every whole object in `players.d` that begins with the same bytes, in this
//! save or another, agrees on the rest: its strings and effects. At least its fixed fields
//! must be there, from its number to `no_loot`: fewer bytes match objects that differ. Where
//! it was is not known (worn, carried, or inside the bag before it), so it goes straight into
//! the inventory. Then come the right count, and the aliases that are whole, which are none if
//! the cut came before them. What came after the cut is lost: nothing is made up. [`Cut`] says
//! what came back, what was inferred, what was lost and why, and what is not known.

use std::fmt;
use std::ops::Range;

use super::saves::{self, CutAt, CutOff, OBJECT_FIXED, OBJECT_PLACE};

/// A mended save. It checks as exact, but it is not a save that the server wrote: what came
/// after the cut is lost, and the item that the cut went through may be inferred. Only [`mend`]
/// makes one, and only step 4 of [`recover_saves`](crate::runtime::recover_saves) puts one in a
/// character's place, after keeping the damaged file; installing it consumes it.
#[derive(Debug)]
pub struct Mended {
    bytes: Vec<u8>,
    cut: Cut,
}

impl Mended {
    /// The bytes of the mended save, to write.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// What the mended save has of the damaged one, once it is in place.
    pub fn into_cut(self) -> Cut {
        self.cut
    }
}

/// Where a save was cut off, and so what the mended save has of it. Its
/// [`Display`](fmt::Display) says so to the owner: what is back, what is lost, what is inferred,
/// and what is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Before the number of items: whether it had any items or aliases is not known.
    BeforeItems,
    /// In the items. The first `whole` of the `were` items are whole and come back unchanged,
    /// and `through` says what became of the next one.
    InItems {
        were: u16,
        whole: u16,
        through: Through,
    },
    /// After its `items`, all of which come back, and before the number of aliases: whether it
    /// had any aliases is not known.
    BeforeAliases { items: u16 },
    /// In the aliases. All the `items` come back, and the first `whole` of the `were` aliases.
    InAliases { items: u16, were: u8, whole: u8 },
}

/// The item that a cut in the items went through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Through {
    /// None: the cut fell just after a whole item.
    Nothing,
    /// Completed, and put in the inventory, since where it was is not known. Its bytes after the
    /// cut are inferred: every one of the `from` whole items in `players.d` that begin with the
    /// same bytes has the same ones. `short` is its short description, as the game shows it.
    Completed { short: String, from: usize },
    /// Lost.
    Lost(Unknown),
}

/// Why the item that the cut went through could not be completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// Only `bytes` of it are left, fewer than its fixed fields: items that differ can begin
    /// with those.
    TooShort { bytes: usize },
    /// No whole item in `players.d` begins with the same bytes.
    NoneLike,
    /// The `of` whole items that begin with the same bytes are `kinds` different items.
    Differ { kinds: usize, of: usize },
}

/// Why [`mend`] made nothing. The damaged save is left as it is.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The save it made does not check as exact: a fault of this code.
    NotExact(saves::Problem),
    /// Every item number is taken, so the item that the cut went through cannot have one.
    NoItemNumber,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NotExact(problem) => write!(
                f,
                "the mended save would not check as exact ({problem}), which is a fault of tw"
            ),
            Refused::NoItemNumber => write!(f, "every item number is taken"),
        }
    }
}

/// "1 item", "3 items".
fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// "all 5 of its items are back", and the like.
fn all_back(n: usize) -> String {
    match n {
        0 => "it had no items".to_string(),
        1 => "its 1 item is back".to_string(),
        n => format!("all {n} of its items are back"),
    }
}

impl fmt::Display for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NO_ALIASES: &str = "any aliases it had are lost";
        match self {
            Cut::BeforeItems => write!(
                f,
                "the file stops before the number of its items, so any items and aliases it had \
                 are lost"
            ),
            Cut::InItems {
                were,
                whole,
                through,
            } => {
                let were = usize::from(*were);
                let completed = matches!(through, Through::Completed { .. });
                let back = usize::from(*whole) + usize::from(completed);
                let lost = were - back;
                if back == were {
                    write!(f, "{}; {NO_ALIASES}", all_back(were))?;
                } else if back == 0 {
                    write!(
                        f,
                        "its {} and any aliases it had are lost",
                        count(were, "item", "items")
                    )?;
                } else {
                    write!(
                        f,
                        "{back} of its {were} items are back; {} and any aliases it had are lost",
                        count(lost, "item", "items")
                    )?;
                }
                match through {
                    Through::Nothing => Ok(()),
                    Through::Completed { short, from } => write!(
                        f,
                        ". The item that the cut went through, {short}, is completed from {} the \
                         same way, and is in the inventory: where it was is not known",
                        if *from == 1 {
                            "the 1 whole item in players.d that begins".to_string()
                        } else {
                            format!("the {from} whole items in players.d that begin")
                        }
                    ),
                    Through::Lost(why) => {
                        write!(f, ". The item that the cut went through is lost: ")?;
                        match why {
                            Unknown::TooShort { bytes } => write!(
                                f,
                                "only {} of it {} left, too few to tell which item it was",
                                count(*bytes, "byte", "bytes"),
                                if *bytes == 1 { "is" } else { "are" }
                            ),
                            Unknown::NoneLike => {
                                write!(f, "no whole item in players.d begins the same way")
                            }
                            Unknown::Differ { kinds, of } => write!(
                                f,
                                "the {of} whole items in players.d that begin the same way are \
                                 {kinds} different items"
                            ),
                        }
                    }
                }
            }
            Cut::BeforeAliases { items } => {
                write!(f, "{}; {NO_ALIASES}", all_back(usize::from(*items)))
            }
            Cut::InAliases { items, were, whole } => {
                let (were, whole) = (usize::from(*were), usize::from(*whole));
                let lost = count(were - whole, "alias is", "aliases are");
                if whole == 0 {
                    write!(f, "{}; its {lost} lost", all_back(usize::from(*items)))
                } else {
                    write!(
                        f,
                        "{}, and {whole} of its {were} aliases; {lost} lost",
                        all_back(usize::from(*items))
                    )
                }
            }
        }
    }
}

/// Every whole object of the other saves, without its place, for [`mend`] to complete a cut
/// one from.
#[derive(Default)]
pub struct Evidence {
    objects: Vec<Vec<u8>>,
}

impl Evidence {
    /// The objects of `save`, if it is exact.
    pub fn add(&mut self, save: &[u8]) {
        if saves::check(save).is_err() {
            return;
        }
        // An exact save is a cut-off one with nothing cut: its count and objects read.
        let objects_at = i32::from_le_bytes(save[12..16].try_into().unwrap()) as usize;
        let count = u16::from_le_bytes([save[objects_at], save[objects_at + 1]]);
        let mut at = objects_at + 2;
        for _ in 0..count {
            let place = saves::object_place(&save[at..]).expect("an exact save's object");
            let end = at + place + OBJECT_PLACE + 30;
            self.objects.push(unplaced(&save[at..end]));
            at = end;
        }
    }
}

/// An object, or the start of one, without its place fields.
fn unplaced(object: &[u8]) -> Vec<u8> {
    match saves::object_place(object) {
        Some(place) => {
            let after = (place + OBJECT_PLACE).min(object.len());
            [&object[..place], &object[after..]].concat()
        }
        None => object.to_vec(),
    }
}

/// What the object that begins with `start` must be: the one that every whole object in
/// `own` and `evidence` that begins so agrees on, without its place, and how many there are.
fn complete(
    start: &[u8],
    own: &[Vec<u8>],
    evidence: &Evidence,
) -> Result<(Vec<u8>, usize), Unknown> {
    if start.len() < OBJECT_FIXED {
        return Err(Unknown::TooShort { bytes: start.len() });
    }
    let start = unplaced(start);
    let own: Vec<Vec<u8>> = own.iter().map(|o| unplaced(o)).collect();
    // Each different object that begins so, and how many there are of it.
    let mut found: Vec<(&Vec<u8>, usize)> = Vec::new();
    let all = own.iter().chain(&evidence.objects);
    for object in all.filter(|o| o.starts_with(&start)) {
        match found.iter_mut().find(|(o, _)| *o == object) {
            Some((_, n)) => *n += 1,
            None => found.push((object, 1)),
        }
    }
    match found[..] {
        [] => Err(Unknown::NoneLike),
        [(object, n)] => Ok((object.clone(), n)),
        _ => Err(Unknown::Differ {
            kinds: found.len(),
            of: found.iter().map(|(_, n)| n).sum(),
        }),
    }
}

/// An object's short description, printable.
fn short_description(object: &[u8]) -> String {
    let short = saves::object_string(object, 1).expect("a whole object's short description");
    let short = String::from_utf8_lossy(short);
    short.chars().filter(|c| !c.is_control()).collect()
}

/// Whether mending `cut` would use [`Evidence`].
pub fn needs_evidence(cut: &CutOff) -> bool {
    match &cut.at {
        CutAt::Objects { partial, .. } => partial.as_ref().is_some_and(|p| p.len() >= OBJECT_FIXED),
        _ => false,
    }
}

/// Mend `damaged`, which [`saves::cut_off`] found to be `cut`.
pub fn mend(damaged: &[u8], cut: &CutOff, evidence: &Evidence) -> Result<Mended, Refused> {
    let bytes = |range: &Range<usize>| &damaged[range.clone()];
    let mut objects: Vec<Vec<u8>> = cut.objects.iter().map(|o| bytes(o).to_vec()).collect();
    let whole = u16::try_from(objects.len()).expect("no more objects than the count gives");
    let (outcome, aliases): (Cut, &[Range<usize>]) = match &cut.at {
        CutAt::ObjectCount => (Cut::BeforeItems, &[]),
        CutAt::Objects { count, partial } => {
            let through = match partial {
                None => Through::Nothing,
                Some(partial) => match complete(bytes(partial), &objects, evidence) {
                    Err(why) => Through::Lost(why),
                    Ok((object, from)) => {
                        objects.push(placed(&object, &objects)?);
                        let short = short_description(objects.last().unwrap());
                        Through::Completed { short, from }
                    }
                },
            };
            let outcome = Cut::InItems {
                were: *count,
                whole,
                through,
            };
            (outcome, &[])
        }
        CutAt::AliasCount => (Cut::BeforeAliases { items: whole }, &[]),
        CutAt::Aliases { count, whole: kept } => {
            let outcome = Cut::InAliases {
                items: whole,
                were: *count,
                whole: u8::try_from(kept.len()).expect("no more aliases than the count gives"),
            };
            (outcome, kept)
        }
    };

    let mut save = damaged[..cut.objects_at].to_vec();
    save.extend(
        u16::try_from(objects.len())
            .expect("no more objects than the count gives")
            .to_le_bytes(),
    );
    for object in &objects {
        save.extend(object);
    }
    let aliases_at = i32::try_from(save.len()).expect("a save is far smaller");
    save[16..20].copy_from_slice(&aliases_at.to_le_bytes());
    save.push(u8::try_from(aliases.len()).expect("no more aliases than the count gives"));
    for alias in aliases {
        save.extend(bytes(alias));
    }
    saves::check(&save).map_err(Refused::NotExact)?;
    Ok(Mended {
        bytes: save,
        cut: outcome,
    })
}

/// `object`, which has no place fields, in the inventory: position -1, owner 0, and the next
/// number, which no whole object has, and so no object inside it either.
fn placed(object: &[u8], whole: &[Vec<u8>]) -> Result<Vec<u8>, Refused> {
    let ident = |o: &Vec<u8>| {
        let at = saves::object_place(o).expect("a whole object") + 4;
        i16::from_le_bytes([o[at], o[at + 1]])
    };
    let next = whole
        .iter()
        .map(ident)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(Refused::NoItemNumber)?;
    let place = saves::object_place(object).expect("the object that every like it agrees on");
    let mut placed = object[..place].to_vec();
    placed.extend((-1i16).to_le_bytes()); // position: not worn
    placed.extend(0i16.to_le_bytes()); // owner: in no container
    placed.extend(next.to_le_bytes());
    placed.extend(&object[place..]);
    Ok(placed)
}
