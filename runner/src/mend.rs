//! Mend a save that was cut off at the end, as `k/krin` and `m/maxx` in the repository's
//! `lib/players.d` are: see [`savefile::cut_off`]. Recovery does this before each start; see
//! step 4 of [`crate::runtime::recover_saves`].
//!
//! The mended save has the character of the damaged one, the password included, and every item that
//! is whole. The item that the cut went through is kept only if every whole item in `players.d` that
//! begins with the same bytes, in this save or another, agrees on the rest: its texts and effects. At
//! least its numbers must be there, from the one of its kind to `no_loot`: fewer bytes match items that
//! differ. Where it was is not known (worn, carried, or inside the bag before it), so it goes straight
//! into the inventory. Then come the aliases that are whole, which are none if the cut came before them.
//! What came after the cut is lost: nothing is made up. [`Cut`] says what came back, what was
//! inferred, what was lost and why, and what is not known.
//!
//! It is written as a server would write it, so it is a save that every server reads.

use std::fmt;

use savefile::{Begun, CutAt, CutOff, Holder, Item, Items, Note, TooLong};

use crate::saves::Whole;

/// A mended save. It is whole, but it is not a save that the server wrote: what came after the cut is
/// lost, and the item that the cut went through may be inferred. Only [`mend`] makes one, and only
/// step 4 of [`recover_saves`](crate::runtime::recover_saves) puts one in a character's place,
/// after keeping the damaged file.
pub struct Mended {
    pub save: Whole,
    pub cut: Cut,
    /// What else the damaged file had that no server would keep.
    pub notes: Vec<Note>,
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
        were: usize,
        whole: usize,
        through: Through,
    },
    /// After its `items`, all of which come back, and before the number of aliases: whether it
    /// had any aliases is not known.
    BeforeAliases { items: usize },
    /// In the aliases. All the `items` come back, and the first `whole` of the `were` aliases.
    InAliases {
        items: usize,
        were: usize,
        whole: usize,
    },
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
                let completed = matches!(through, Through::Completed { .. });
                let back = whole + usize::from(completed);
                let lost = were - back;
                if back == *were {
                    write!(f, "{}; {NO_ALIASES}", all_back(*were))?;
                } else if back == 0 {
                    write!(
                        f,
                        "its {} and any aliases it had are lost",
                        count(*were, "item", "items")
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
                write!(f, "{}; {NO_ALIASES}", all_back(*items))
            }
            Cut::InAliases { items, were, whole } => {
                let lost = count(were - whole, "alias is", "aliases are");
                if *whole == 0 {
                    write!(f, "{}; its {lost} lost", all_back(*items))
                } else {
                    write!(
                        f,
                        "{}, and {whole} of its {were} aliases; {lost} lost",
                        all_back(*items)
                    )
                }
            }
        }
    }
}

/// Every whole item of the other saves, for [`mend`] to complete a cut one from.
#[derive(Default)]
pub struct Evidence {
    items: Vec<Item>,
}

impl Evidence {
    /// The items of `save`, if it is whole.
    pub fn add(&mut self, save: Vec<u8>) {
        if let Ok(save) = Whole::read(save) {
            let items = save.save().items.iter();
            self.items.extend(items.map(|(_, _, item)| item.clone()));
        }
    }
}

/// What the item that begins so must be: the one that every whole item in `own` and `evidence` that
/// begins so agrees on, and how many there are.
fn complete(begun: Begun, own: &Items, evidence: &Evidence) -> Result<(Item, usize), Unknown> {
    if begun.len() < Begun::NUMBERS {
        return Err(Unknown::TooShort { bytes: begun.len() });
    }
    // Each different item that begins so, and how many there are of it.
    let mut found: Vec<(&Item, usize)> = Vec::new();
    let own = own.iter().map(|(_, _, item)| item);
    for item in own.chain(&evidence.items).filter(|i| begun.may_be(i)) {
        match found.iter_mut().find(|(other, _)| *other == item) {
            Some((_, n)) => *n += 1,
            None => found.push((item, 1)),
        }
    }
    match found[..] {
        [] => Err(Unknown::NoneLike),
        [(item, n)] => Ok((item.clone(), n)),
        _ => Err(Unknown::Differ {
            kinds: found.len(),
            of: found.iter().map(|(_, n)| n).sum(),
        }),
    }
}

/// An item's short description, printable.
fn short_description(item: &Item) -> String {
    let short = String::from_utf8_lossy(item.short_description.as_bytes());
    short.chars().filter(|c| !c.is_control()).collect()
}

/// Whether mending `cut` would use [`Evidence`].
pub fn needs_evidence(cut: &CutOff) -> bool {
    matches!(&cut.at, CutAt::InItems { begun: Some(begun), .. } if begun.len() >= Begun::NUMBERS)
}

/// Mends what [`savefile::cut_off`] has found. With the rest of the item that the cut went through, the
/// longest save there can be may have no room any more: then it stays as it is.
pub fn mend(cut: CutOff, evidence: &Evidence) -> Result<Mended, TooLong> {
    let CutOff {
        mut save,
        notes,
        at,
    } = cut;
    let items = save.items.len();
    let cut = match at {
        CutAt::BeforeItems => Cut::BeforeItems,
        CutAt::InItems { were, begun } => {
            let completed = begun.map(|begun| complete(begun, &save.items, evidence));
            let through = match completed {
                None => Through::Nothing,
                Some(Err(why)) => Through::Lost(why),
                Some(Ok((item, from))) => {
                    let short = short_description(&item);
                    let added = save.items.add(Holder::Carried, item);
                    added.expect("the file counts more than are whole");
                    Through::Completed { short, from }
                }
            };
            Cut::InItems {
                were,
                whole: items,
                through,
            }
        }
        CutAt::BeforeAliases => Cut::BeforeAliases { items },
        CutAt::InAliases { were, whole } => Cut::InAliases { items, were, whole },
    };
    let save = Whole::of(save)?;
    Ok(Mended { save, cut, notes })
}

#[cfg(test)]
mod tests {
    use savefile::{Change, Save, cut_off};

    use super::*;
    use crate::saves::tests::{add_alias, end, file, first, item, set, worn};

    /// A worn helmet, a bag that holds a sword, two potions, and three aliases.
    fn rich() -> Save {
        let mut save = Save::default();
        let mut add = |holder, item| save.items.add(holder, item).unwrap();
        add(worn(6), item(3100, "a helmet"));
        let bag = add(Holder::Carried, item(3101, "a bag"));
        add(Holder::In(bag), item(3010, "a sword"));
        add(Holder::Carried, item(3200, "a red potion"));
        add(Holder::Carried, item(3201, "a blue potion"));
        for (word, line) in [("k", "kill"), ("l", "look"), ("gg", "get all corpse")] {
            add_alias(&mut save, word, line);
        }
        save
    }

    fn evidence<const N: usize>(saves: [&Save; N]) -> Evidence {
        let mut evidence = Evidence::default();
        for save in saves {
            evidence.add(file(save));
        }
        evidence
    }

    fn mended(damaged: &[u8], evidence: &Evidence) -> Mended {
        mend(cut_off(damaged).expect("cut off"), evidence).unwrap()
    }

    fn completed(short: &str, from: usize) -> Through {
        let short = short.to_string();
        Through::Completed { short, from }
    }

    /// Each way in which a file can end too early after the character, from its first byte to its last:
    /// where it was cut, what is said, and which items and aliases are back.
    #[test]
    fn each_kind_of_cut_is_mended() {
        let save = rich();
        let file = file(&save);
        let end = |n| end(&save, n);
        let items = |whole, through| Cut::InItems {
            were: 5,
            whole,
            through,
        };
        let too_short = |bytes| Through::Lost(Unknown::TooShort { bytes });
        let aliases = |whole| Cut::InAliases {
            items: 5,
            were: 3,
            whole,
        };
        let all = Begun::NUMBERS;
        let others = evidence([&save]);
        for (len, cut, back) in [
            (end(0) - 2, Cut::BeforeItems, (0, 0)),
            (end(0) - 1, Cut::BeforeItems, (0, 0)),
            (end(0), items(0, Through::Nothing), (0, 0)),
            (end(3), items(3, Through::Nothing), (3, 0)),
            (end(3) + 1, items(3, too_short(1)), (3, 0)),
            (end(3) + all - 1, items(3, too_short(all - 1)), (3, 0)),
            (end(3) + all, items(3, completed("a red potion", 1)), (4, 0)),
            (end(4) - 1, items(3, completed("a red potion", 1)), (4, 0)),
            (end(5) - 1, items(4, completed("a blue potion", 1)), (5, 0)),
            (end(5), Cut::BeforeAliases { items: 5 }, (5, 0)),
            (end(5) + 1, aliases(0), (5, 0)),
            (file.len() - 1, aliases(2), (5, 2)),
        ] {
            let mended = mended(&file[..len], &others);
            assert_eq!(mended.cut, cut, "cut at {len}");
            assert_eq!(mended.notes, []);
            let back = first(&save, back.0, back.1);
            assert!(*mended.save.save() == back, "cut at {len}");
        }
        // The sword was in the bag. Where it was is not known, although the last byte that is gone is one
        // of its effects.
        let mended = mended(&file[..end(3) - 1], &others);
        assert_eq!(mended.cut, items(2, completed("a sword", 1)));
        let mut back = first(&save, 2, 0);
        back.items
            .add(Holder::Carried, item(3010, "a sword"))
            .unwrap();
        assert!(*mended.save.save() == back);
    }

    /// The item that was cut is completed only when all items that begin the same agree.
    #[test]
    fn the_cut_item_needs_agreement() {
        let save = rich();
        // Cut inside the red potion's short description, after "a red". Every item is named "sword".
        let damaged = &file(&save)[..end(&save, 3) + Begun::NUMBERS + 1 + 5 + 1 + 5];
        assert!(needs_evidence(&cut_off(damaged).unwrap()));
        let through = |evidence| match mended(damaged, &evidence).cut {
            Cut::InItems { through, .. } => through,
            other => panic!("{other:?}"),
        };
        let agree = evidence([&save, &save]);
        assert_eq!(through(agree), completed("a red potion", 2));
        // Another save has an item that begins the same and differs after the cut.
        let mut other = Save::default();
        let potato = item(3200, "a red potato");
        other.items.add(Holder::Carried, potato).unwrap();
        let differ = Through::Lost(Unknown::Differ { kinds: 2, of: 3 });
        assert_eq!(through(evidence([&save, &other, &save])), differ);
        let none = || Through::Lost(Unknown::NoneLike);
        assert_eq!(through(Evidence::default()), none());
        // A damaged save adds nothing.
        let mut cut = Evidence::default();
        cut.add(damaged.to_vec());
        assert_eq!(through(cut), none());
    }

    /// The whole items of the damaged save count as much as those of the others, wherever they are.
    #[test]
    fn the_cut_item_can_be_completed_from_its_own_save() {
        let mut save = Save::default();
        for holder in [worn(2), Holder::Carried, worn(17)] {
            save.items.add(holder, item(3200, "a potion")).unwrap();
        }
        let damaged = &file(&save)[..end(&save, 3) - 10];
        let mended = mended(damaged, &Evidence::default());
        let through = completed("a potion", 2);
        let (were, whole) = (3, 2);
        assert_eq!(
            mended.cut,
            Cut::InItems {
                were,
                whole,
                through
            }
        );
        let last = mended.save.save().items.iter().last().unwrap();
        assert_eq!((last.1, last.2), (Holder::Carried, &item(3200, "a potion")));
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
    }

    #[test]
    fn other_damage_is_not_a_cut() {
        let save = rich();
        let (file, items_at) = (file(&save), end(&save, 0) - 2);
        let cut = &file[..items_at + 40];
        assert!(cut_off(cut).is_some());
        let changed = |at, number| {
            let mut changed = cut.to_vec();
            set(&mut changed, at, number);
            changed
        };
        let items_at = items_at as i32;
        for (what, damaged) in [
            ("a whole save", file.clone()),
            ("a byte too many", [&file[..], &[0]].concat()),
            ("the first number", changed(0, 1)),
            ("another version", changed(4, 32)),
            ("aliases in the items", changed(16, items_at + 10)),
            ("items in the character", changed(12, items_at - 1)),
            (
                "cut in the character",
                cut[..items_at as usize - 1].to_vec(),
            ),
        ] {
            assert_eq!(cut_off(&damaged), None, "{what}");
        }
        // A byte between the items and the aliases, which the header counts, and a cut in the aliases.
        let aliases_at = end(&save, 5);
        let mut gap = file.clone();
        gap.insert(aliases_at, 200);
        set(&mut gap, 16, aliases_at as i32 + 1);
        assert_eq!(cut_off(&gap[..gap.len() - 3]), None);
    }

    /// The byte after the tongues means nothing, and saves of the first servers have one there.
    #[test]
    fn what_no_server_keeps_is_said() {
        let save = rich();
        let mut damaged = file(&save)[..end(&save, 5)].to_vec();
        damaged[20 + 4 + 20] = 7;
        let mended = mended(&damaged, &Evidence::default());
        let changes = mended.notes.iter().map(|note| note.change);
        assert!(changes.eq([Change::NoTongue]), "{:?}", mended.notes);
        assert!(*mended.save.save() == first(&save, 5, 0));
    }
}
