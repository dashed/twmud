//! Mend a save that was cut off at the end, as `k/krin` and `m/maxx` in the repository's
//! `lib/players.d` are: see [`saves::cut_off`]. Recovery does this before each start; see
//! step 4 of [`crate::runtime::recover_saves`].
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

use crate::saves::{self, CutAt, CutOff, OBJECT_FIXED, OBJECT_PLACE};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saves::tests::{Save, object, player};

    /// An object's game number, short description, and place: position, owner and number.
    type Object<'a> = (u16, &'a str, (i16, i16, i16));

    /// An exact save with `objects` and `aliases`.
    fn save_with(objects: &[Object], aliases: &[(&str, &str)]) -> Vec<u8> {
        let mut s = Save::default();
        s.d(0x1bad_c0de).d(33).d(0).d(0).d(0);
        let player_at = s.0.len();
        player(&mut s, "A tester stands here.");
        let objects_at = s.0.len();
        s.w(objects.len() as u16);
        for &(vnum, short, place) in objects {
            object(&mut s, vnum, short, place);
        }
        let aliases_at = s.0.len();
        s.b(aliases.len() as u8);
        for (pattern, alias) in aliases {
            s.s(pattern).s(alias);
        }
        s.patch(8, player_at);
        s.patch(12, objects_at);
        s.patch(16, aliases_at);
        s.0
    }

    /// A worn helmet, a bag that holds a sword, two potions, and three aliases.
    const RICH: [Object; 5] = [
        (3100, "a helmet", (6, 0, 1)),
        (3101, "a bag", (-1, 0, 2)),
        (3010, "a sword", (-1, 2, 3)),
        (3200, "a red potion", (-1, 0, 4)),
        (3201, "a blue potion", (-1, 0, 5)),
    ];

    const ALIASES: [(&str, &str); 3] = [("k", "kill"), ("l", "look"), ("gg", "get all corpse")];

    fn rich() -> Vec<u8> {
        save_with(&RICH, &ALIASES)
    }

    fn header(save: &[u8], field: usize) -> usize {
        i32::from_le_bytes(save[4 * field..4 * field + 4].try_into().unwrap()) as usize
    }

    /// Every object of an exact save, as bytes.
    fn objects_of(save: &[u8]) -> Vec<Vec<u8>> {
        let cut = cut_off(&save[..header(save, 4)]).expect("cut at the aliases");
        cut.objects
            .iter()
            .map(|o| save[o.clone()].to_vec())
            .collect()
    }

    fn cut_off(bytes: &[u8]) -> Option<CutOff> {
        saves::cut_off(bytes)
    }

    #[test]
    fn an_exact_save_is_not_cut_off() {
        let save = rich();
        assert_eq!(saves::check(&save), Ok(()));
        assert_eq!(cut_off(&save), None);
        let mut longer = save.clone();
        longer.push(0);
        assert_eq!(
            cut_off(&longer),
            None,
            "bytes after the aliases are not a cut"
        );
    }

    /// The rule for every cut, with and without other saves to complete an object from.
    #[test]
    fn every_cut_is_mended_exactly_or_refused() {
        let save = rich();
        let (objects_at, aliases_at) = (header(&save, 3), header(&save, 4));
        let whole = objects_of(&save);
        // Where each object ends.
        let ends: Vec<usize> = (0..=whole.len())
            .map(|n| objects_at + 2 + whole[..n].iter().map(Vec::len).sum::<usize>())
            .collect();
        let mut others = Evidence::default();
        others.add(&save);
        let mut completed = 0;
        for len in 0..save.len() {
            let damaged = &save[..len];
            let Some(cut) = cut_off(damaged) else {
                assert!(
                    len < objects_at,
                    "refused a cut at {len} after the player section"
                );
                continue;
            };
            assert!(len >= objects_at, "took a cut at {len} for a mendable one");
            for evidence in [&Evidence::default(), &others] {
                let m = mend(damaged, &cut, evidence).expect("mended");
                let bytes = m.bytes().to_vec();
                assert_eq!(saves::check(&bytes), Ok(()), "cut at {len}");
                // Header and player section unchanged, apart from where the aliases start.
                assert_eq!(bytes[..16], save[..16]);
                assert_eq!(bytes[20..objects_at], save[20..objects_at]);
                let back = objects_of(&bytes);
                let aliases = &bytes[header(&bytes, 4)..];
                match m.into_cut() {
                    Cut::BeforeItems => {
                        assert!(len < objects_at + 2, "cut at {len}");
                        assert!(back.is_empty() && aliases == [0]);
                    }
                    Cut::InItems {
                        were,
                        whole: kept,
                        through,
                    } => {
                        let kept = usize::from(kept);
                        assert_eq!(were, 5);
                        assert!(ends[kept] <= len && len < ends[kept + 1], "cut at {len}");
                        assert_eq!(back[..kept], whole[..kept], "cut at {len}");
                        assert_eq!(aliases, [0], "no aliases");
                        let left = len - ends[kept];
                        match through {
                            Through::Nothing => {
                                assert_eq!((left, back.len()), (0, kept));
                            }
                            Through::Lost(Unknown::TooShort { bytes }) => {
                                assert_eq!(bytes, left);
                                assert!(0 < left && left < OBJECT_FIXED);
                                assert_eq!(back.len(), kept);
                            }
                            Through::Lost(Unknown::NoneLike) => {
                                // The objects of the save itself all differ.
                                assert!(left >= OBJECT_FIXED);
                                assert!(evidence.objects.is_empty());
                                assert_eq!(back.len(), kept);
                            }
                            Through::Lost(other) => panic!("{other:?} at {len}"),
                            Through::Completed { short, from } => {
                                completed += 1;
                                assert!(left >= OBJECT_FIXED);
                                assert!(std::ptr::eq(evidence, &others));
                                // Only the object itself, in the other copy of the save: the
                                // objects before it in the damaged one have other numbers.
                                assert_eq!(from, 1);
                                let expected_short = saves::object_string(&whole[kept], 1);
                                assert_eq!(Some(short.as_bytes()), expected_short);
                                // The object that was cut, in the inventory, with the next
                                // number.
                                let mut expected = whole[kept].clone();
                                let place = saves::object_place(&expected).unwrap();
                                let ident = 1 + kept as i16;
                                let placed = [
                                    (-1i16).to_le_bytes(),
                                    0i16.to_le_bytes(),
                                    ident.to_le_bytes(),
                                ];
                                expected.splice(place..place + 6, placed.concat());
                                assert_eq!(back[kept..], [expected], "cut at {len}");
                            }
                        }
                    }
                    Cut::BeforeAliases { items } => {
                        assert_eq!((len, items), (aliases_at, 5));
                        assert_eq!(bytes[..aliases_at], save[..aliases_at]);
                        assert_eq!(aliases, [0]);
                    }
                    Cut::InAliases {
                        items,
                        were,
                        whole: kept,
                    } => {
                        assert!(len > aliases_at, "cut at {len}");
                        assert_eq!((items, were), (5, 3));
                        // All objects, and every alias pair before the cut behind their number.
                        assert_eq!(bytes[..aliases_at], save[..aliases_at]);
                        let pair_ends: Vec<usize> = (0..=ALIASES.len())
                            .map(|n| {
                                let pairs = ALIASES[..n].iter();
                                let len = pairs.map(|(p, a)| 2 + p.len() + a.len());
                                aliases_at + 1 + len.sum::<usize>()
                            })
                            .collect();
                        let pairs = pair_ends.iter().filter(|end| **end <= len).count() - 1;
                        assert_eq!(usize::from(kept), pairs, "cut at {len}");
                        let kept_pairs = &save[aliases_at + 1..pair_ends[pairs]];
                        assert_eq!(bytes[aliases_at + 1..], *kept_pairs);
                    }
                }
            }
        }
        assert!(completed > 100, "{completed}");
    }

    #[test]
    fn aliases_that_are_whole_are_kept() {
        let save = rich();
        let aliases_at = header(&save, 4);
        // Cut in the middle of the third alias.
        let damaged = &save[..save.len() - 3];
        let m = mend(damaged, &cut_off(damaged).unwrap(), &Evidence::default()).unwrap();
        assert_eq!(m.bytes()[..aliases_at], save[..aliases_at]);
        assert_eq!(m.bytes(), save_with(&RICH, &[("k", "kill"), ("l", "look")]));
        let expected = Cut::InAliases {
            items: 5,
            were: 3,
            whole: 2,
        };
        assert_eq!(m.into_cut(), expected);
        // Cut before the number of aliases.
        let damaged = &save[..aliases_at];
        let m = mend(damaged, &cut_off(damaged).unwrap(), &Evidence::default()).unwrap();
        assert_eq!(m.into_cut(), Cut::BeforeAliases { items: 5 });
    }

    /// What became of the object that the cut went through.
    fn through(damaged: &[u8], evidence: &Evidence) -> (usize, Through) {
        let m = mend(damaged, &cut_off(damaged).unwrap(), evidence).unwrap();
        let back = objects_of(m.bytes()).len();
        match m.into_cut() {
            Cut::InItems { through, .. } => (back, through),
            other => panic!("{other:?}"),
        }
    }

    /// The object that was cut is completed only when all objects that begin the same agree,
    /// and it is never taken from a few bytes.
    #[test]
    fn the_cut_object_needs_its_fixed_fields_and_agreement() {
        let save = rich();
        let objects = objects_of(&save);
        let start = header(&save, 3) + 2 + objects[..3].iter().map(Vec::len).sum::<usize>();
        // Cut inside the red potion's short description, after "a red". Every object is
        // named "sword".
        let damaged = &save[..start + OBJECT_FIXED + 1 + 5 + 1 + 5];
        assert!(needs_evidence(&cut_off(damaged).unwrap()));
        let mut agree = Evidence::default();
        agree.add(&save);
        agree.add(&save);
        let short = "a red potion".to_string();
        let completed = Through::Completed { short, from: 2 };
        assert_eq!(through(damaged, &agree), (4, completed));

        // Another save has an object that begins the same and differs after the cut.
        let other = save_with(&[(3200, "a red potato", (-1, 0, 1))], &[]);
        let mut disagree = Evidence::default();
        disagree.add(&save);
        disagree.add(&other);
        let differ = Through::Lost(Unknown::Differ { kinds: 2, of: 2 });
        assert_eq!(through(damaged, &disagree), (3, differ));
        // None like it at all.
        let none = Through::Lost(Unknown::NoneLike);
        assert_eq!(through(damaged, &Evidence::default()), (3, none));

        // Not even all of the fixed fields: lost, whatever the others say.
        let short = &save[..start + OBJECT_FIXED - 1];
        assert!(!needs_evidence(&cut_off(short).unwrap()));
        let too_short = Unknown::TooShort {
            bytes: OBJECT_FIXED - 1,
        };
        assert_eq!(through(short, &agree), (3, Through::Lost(too_short)));

        // A damaged save adds nothing.
        let mut none = Evidence::default();
        none.add(&save[..save.len() - 1]);
        assert!(none.objects.is_empty());
    }

    /// The whole objects of the damaged save count as much as those of the others: here they
    /// are the only ones like it, and then one that differs in another save.
    #[test]
    fn the_cut_object_can_be_completed_from_its_own_save() {
        let objects = [
            (3200, "a potion", (2, 0, 1)),
            (3200, "a potion", (-1, 0, 2)),
            (3200, "a potion", (17, 0, 3)),
        ];
        let save = save_with(&objects, &[("k", "kill")]);
        let damaged = &save[..header(&save, 4) - 10];
        let cut = cut_off(damaged).unwrap();
        let m = mend(damaged, &cut, &Evidence::default()).unwrap();
        let mut moved = objects;
        moved[2].2.0 = -1;
        assert_eq!(m.bytes(), save_with(&moved, &[]));
        let short = "a potion".to_string();
        let completed = Through::Completed { short, from: 2 };
        assert_eq!(through(damaged, &Evidence::default()), (3, completed));

        let mut other = Evidence::default();
        other.add(&save_with(&[(3200, "a potion", (-1, 0, 1))], &[]));
        let short = "a potion".to_string();
        let completed = Through::Completed { short, from: 3 };
        assert_eq!(through(damaged, &other), (3, completed));
    }

    #[test]
    fn what_came_back_in_words() {
        let scroll = |from| Through::Completed {
            short: "a scroll of recall".to_string(),
            from,
        };
        let items = |were, whole, through| {
            Cut::InItems {
                were,
                whole,
                through,
            }
            .to_string()
        };
        assert_eq!(
            items(67, 57, scroll(919)),
            "58 of its 67 items are back; 9 items and any aliases it had are lost. The item that \
             the cut went through, a scroll of recall, is completed from the 919 whole items in \
             players.d that begin the same way, and is in the inventory: where it was is not known"
        );
        assert_eq!(
            items(48, 44, scroll(1)),
            "45 of its 48 items are back; 3 items and any aliases it had are lost. The item that \
             the cut went through, a scroll of recall, is completed from the 1 whole item in \
             players.d that begins the same way, and is in the inventory: where it was is not \
             known"
        );
        assert_eq!(
            items(3, 2, Through::Nothing),
            "2 of its 3 items are back; 1 item and any aliases it had are lost"
        );
        assert_eq!(
            items(2, 1, scroll(4)),
            "all 2 of its items are back; any aliases it had are lost. The item that the cut \
             went through, a scroll of recall, is completed from the 4 whole items in players.d \
             that begin the same way, and is in the inventory: where it was is not known"
        );
        assert_eq!(
            items(1, 0, Through::Lost(Unknown::TooShort { bytes: 1 })),
            "its 1 item and any aliases it had are lost. The item that the cut went through is \
             lost: only 1 byte of it is left, too few to tell which item it was"
        );
        assert_eq!(
            items(4, 0, Through::Lost(Unknown::TooShort { bytes: 30 })),
            "its 4 items and any aliases it had are lost. The item that the cut went through is \
             lost: only 30 bytes of it are left, too few to tell which item it was"
        );
        assert_eq!(
            items(4, 2, Through::Lost(Unknown::NoneLike)),
            "2 of its 4 items are back; 2 items and any aliases it had are lost. The item that \
             the cut went through is lost: no whole item in players.d begins the same way"
        );
        assert_eq!(
            items(4, 2, Through::Lost(Unknown::Differ { kinds: 2, of: 7 })),
            "2 of its 4 items are back; 2 items and any aliases it had are lost. The item that \
             the cut went through is lost: the 7 whole items in players.d that begin the same \
             way are 2 different items"
        );
        assert_eq!(
            Cut::BeforeItems.to_string(),
            "the file stops before the number of its items, so any items and aliases it had are \
             lost"
        );
        assert_eq!(
            Cut::BeforeAliases { items: 0 }.to_string(),
            "it had no items; any aliases it had are lost"
        );
        let aliases = |items, were, whole| Cut::InAliases { items, were, whole }.to_string();
        assert_eq!(
            aliases(5, 3, 2),
            "all 5 of its items are back, and 2 of its 3 aliases; 1 alias is lost"
        );
        assert_eq!(
            aliases(1, 2, 0),
            "its 1 item is back; its 2 aliases are lost"
        );
        assert_eq!(
            Refused::NotExact(saves::Problem::Trailing(1)).to_string(),
            "the mended save would not check as exact (1 unexpected bytes after the aliases), \
             which is a fault of tw"
        );
    }

    #[test]
    fn other_damage_is_not_a_cut() {
        let save = rich();
        let objects_at = header(&save, 3);
        let cut = &save[..objects_at + 40];
        assert!(cut_off(cut).is_some());
        let mut magic = cut.to_vec();
        magic[0] ^= 1;
        assert_eq!(cut_off(&magic), None);
        // The header puts the aliases where the objects do not end.
        let mut misplaced = cut.to_vec();
        misplaced[16..20].copy_from_slice(&(objects_at as i32 + 10).to_le_bytes());
        assert_eq!(cut_off(&misplaced), None);
        // A damaged player section.
        let mut player = cut.to_vec();
        player[12..16].copy_from_slice(&(objects_at as i32 - 1).to_le_bytes());
        assert_eq!(cut_off(&player), None);
        // Cut inside the player section.
        assert_eq!(cut_off(&save[..objects_at - 1]), None);
        // A whole save with a byte too many inside the objects.
        let mut grown = save.clone();
        grown.insert(objects_at + 2, 0);
        assert_eq!(cut_off(&grown), None);
        // A byte between the objects and the aliases, which the header counts, and a cut in
        // the aliases.
        let aliases_at = header(&save, 4);
        let mut gap = save.clone();
        gap.insert(aliases_at, 200);
        gap[16..20].copy_from_slice(&(aliases_at as i32 + 1).to_le_bytes());
        assert!(saves::check(&gap).is_err());
        assert_eq!(cut_off(&gap[..gap.len() - 3]), None);
    }
}
