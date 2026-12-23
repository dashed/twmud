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
//! the cut came before them. What came after the cut is lost: nothing is made up.

use std::fmt;
use std::ops::Range;

use crate::saves::{self, CutAliases, CutOff, OBJECT_FIXED, OBJECT_PLACE};

/// A mended save, and what it got back.
#[derive(Debug, PartialEq, Eq)]
pub struct Mending {
    pub save: Vec<u8>,
    pub back: Back,
}

/// The object that the cut went through, completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    /// Its short description, as the game shows it: "a scroll of recall".
    pub short: String,
    /// How many whole objects like it there are, in the save and the others.
    pub from: usize,
}

/// What a mended save got back of the damaged one. Its [`Display`](fmt::Display) says so to
/// the owner, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Back {
    /// The number of objects the damaged file gives, unless the cut came before it.
    pub objects_were: Option<u16>,
    pub objects_back: usize,
    /// The object that the cut went through, if it could be completed. `None` when there was
    /// none, or it was lost.
    pub completed: Option<Completed>,
    /// Set if the cut was in the aliases: the number the file gives, unless the cut came
    /// before it.
    pub aliases_were: Option<Option<u8>>,
    pub aliases_back: usize,
}

fn items(n: usize) -> String {
    if n == 1 {
        "1 item".to_string()
    } else {
        format!("{n} items")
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

impl fmt::Display for Back {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let back = self.objects_back;
        match (self.aliases_were, self.objects_were) {
            (None, None) => write!(f, "its items and aliases are lost")?,
            (None, Some(were)) => match usize::from(were) {
                were if back == were => write!(f, "{}, its aliases are lost", all_back(were))?,
                were if back == 0 => write!(f, "its {} and aliases are lost", items(were))?,
                were => write!(
                    f,
                    "{back} of its {were} items are back, {} and its aliases are lost",
                    items(were - back)
                )?,
            },
            (Some(aliases), _) => match aliases.map(usize::from) {
                Some(were) if self.aliases_back > 0 => write!(
                    f,
                    "{}, {} of its {were} aliases are lost",
                    all_back(back),
                    were - self.aliases_back
                )?,
                _ => write!(f, "{}, its aliases are lost", all_back(back))?,
            },
        }
        match &self.completed {
            Some(Completed { short, from: 1 }) => write!(
                f,
                ". The item that the cut went through, {short}, is completed from the 1 whole \
                 one like it"
            ),
            Some(Completed { short, from }) => write!(
                f,
                ". The item that the cut went through, {short}, is completed from the {from} \
                 whole ones like it"
            ),
            None => Ok(()),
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
fn complete(start: &[u8], own: &[Vec<u8>], evidence: &Evidence) -> Option<(Vec<u8>, usize)> {
    if start.len() < OBJECT_FIXED {
        return None;
    }
    let start = unplaced(start);
    let own: Vec<Vec<u8>> = own.iter().map(|o| unplaced(o)).collect();
    let mut found: Option<(&Vec<u8>, usize)> = None;
    let all = own.iter().chain(&evidence.objects);
    for object in all.filter(|o| o.starts_with(&start)) {
        match &mut found {
            None => found = Some((object, 1)),
            Some((first, n)) if *first == object => *n += 1,
            Some(_) => return None,
        }
    }
    found.map(|(object, n)| (object.clone(), n))
}

/// An object's short description, printable.
fn short_description(object: &[u8]) -> Option<String> {
    let short = String::from_utf8_lossy(saves::object_string(object, 1)?);
    Some(short.chars().filter(|c| !c.is_control()).collect())
}

/// Whether mending `cut` would use [`Evidence`].
pub fn needs_evidence(cut: &CutOff) -> bool {
    cut.partial
        .as_ref()
        .is_some_and(|p| p.len() >= OBJECT_FIXED)
}

/// Mend `damaged`, which [`saves::cut_off`] found to be `cut`. `None` if the result would
/// not check as exact, which would be a fault of this code.
pub fn mend(damaged: &[u8], cut: &CutOff, evidence: &Evidence) -> Option<Mending> {
    let bytes = |range: &Range<usize>| &damaged[range.clone()];
    let mut save = damaged[..cut.objects_at].to_vec();
    let mut objects: Vec<Vec<u8>> = cut.objects.iter().map(|o| bytes(o).to_vec()).collect();
    let completed = cut
        .partial
        .as_ref()
        .and_then(|p| complete(bytes(p), &objects, evidence))
        .and_then(|(object, from)| {
            // The next number, which no whole object has, and no object inside it either.
            let ident = |o: &Vec<u8>| {
                let at = saves::object_place(o).expect("a whole object") + 4;
                i16::from_le_bytes([o[at], o[at + 1]])
            };
            let next = objects
                .iter()
                .map(ident)
                .max()
                .unwrap_or(0)
                .checked_add(1)?;
            let place = saves::object_place(&object)?;
            let mut whole = object[..place].to_vec();
            whole.extend((-1i16).to_le_bytes()); // position: not worn
            whole.extend(0i16.to_le_bytes()); // owner: in no container
            whole.extend(next.to_le_bytes());
            whole.extend(&object[place..]);
            let short = short_description(&whole)?;
            objects.push(whole);
            Some(Completed { short, from })
        });
    save.extend(u16::try_from(objects.len()).ok()?.to_le_bytes());
    for object in &objects {
        save.extend(object);
    }
    let aliases_at = i32::try_from(save.len()).ok()?;
    save[16..20].copy_from_slice(&aliases_at.to_le_bytes());
    let whole: &[Range<usize>] = match &cut.aliases {
        Some(CutAliases { whole, .. }) => whole,
        None => &[],
    };
    save.push(u8::try_from(whole.len()).ok()?);
    for alias in whole {
        save.extend(bytes(alias));
    }
    saves::check(&save).ok()?;
    Some(Mending {
        save,
        back: Back {
            objects_were: cut.count,
            objects_back: objects.len(),
            completed,
            aliases_were: cut.aliases.as_ref().map(|a| a.count),
            aliases_back: whole.len(),
        },
    })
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

    fn rich() -> Vec<u8> {
        save_with(
            &RICH,
            &[("k", "kill"), ("l", "look"), ("gg", "get all corpse")],
        )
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
        let mut others = Evidence::default();
        others.add(&save);
        let mut mended_with_completion = 0;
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
                assert_eq!(saves::check(&m.save), Ok(()), "cut at {len}");
                // Header and player section unchanged, apart from where the aliases start.
                assert_eq!(m.save[..16], save[..16]);
                assert_eq!(m.save[20..objects_at], save[20..objects_at]);
                let back = objects_of(&m.save);
                assert_eq!(m.back.objects_back, back.len());
                let kept = back.len() - usize::from(m.back.completed.is_some());
                assert_eq!(back[..kept], whole[..kept], "cut at {len}");
                if let Some(completed) = &m.back.completed {
                    mended_with_completion += 1;
                    // Only the object itself, in the other copy of the save: the objects
                    // before it in the damaged one have other numbers.
                    assert_eq!(completed.from, 1);
                    let short = saves::object_string(&whole[kept], 1).unwrap();
                    assert_eq!(completed.short.as_bytes(), short);
                    // The object that was cut, in the inventory, with the next number.
                    let mut expected = whole[kept].clone();
                    let place = saves::object_place(&expected).unwrap();
                    let ident = 1 + kept as i16;
                    let placed = [
                        (-1i16).to_le_bytes(),
                        0i16.to_le_bytes(),
                        ident.to_le_bytes(),
                    ];
                    expected.splice(place..place + 6, placed.concat());
                    assert_eq!(back[kept], expected, "cut at {len}");
                    assert!(std::ptr::eq(evidence, &others));
                }
                if len < aliases_at {
                    assert_eq!(m.back.aliases_were, None);
                    assert_eq!(m.save.last(), Some(&0), "no aliases");
                    assert_eq!(m.back.objects_were, (len >= objects_at + 2).then_some(5));
                } else {
                    // All objects, and a prefix of the alias pairs behind their number.
                    assert_eq!((m.back.objects_back, m.back.objects_were), (5, Some(5)));
                    assert_eq!(m.save[..aliases_at], save[..aliases_at]);
                    let pairs = &m.save[aliases_at + 1..];
                    assert!(save[aliases_at + 1..].starts_with(pairs), "cut at {len}");
                    assert_eq!(usize::from(m.save[aliases_at]), m.back.aliases_back);
                }
            }
        }
        assert!(mended_with_completion > 100, "{mended_with_completion}");
    }

    #[test]
    fn aliases_that_are_whole_are_kept() {
        let save = rich();
        let aliases_at = header(&save, 4);
        // Cut in the middle of the third alias.
        let damaged = &save[..save.len() - 3];
        let m = mend(damaged, &cut_off(damaged).unwrap(), &Evidence::default()).unwrap();
        assert_eq!(
            (m.back.aliases_were, m.back.aliases_back),
            (Some(Some(3)), 2)
        );
        assert_eq!(m.save[..aliases_at], save[..aliases_at]);
        assert_eq!(m.save, save_with(&RICH, &[("k", "kill"), ("l", "look")]));
        // Cut before the number of aliases.
        let damaged = &save[..aliases_at];
        let m = mend(damaged, &cut_off(damaged).unwrap(), &Evidence::default()).unwrap();
        assert_eq!((m.back.aliases_were, m.back.aliases_back), (Some(None), 0));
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
        let cut = cut_off(damaged).unwrap();
        assert!(needs_evidence(&cut));
        let mut agree = Evidence::default();
        agree.add(&save);
        agree.add(&save);
        let m = mend(damaged, &cut, &agree).unwrap();
        let completed = m.back.completed.unwrap();
        assert_eq!((m.back.objects_back, completed.from), (4, 2));
        assert_eq!(completed.short, "a red potion");

        // Another save has an object that begins the same and differs after the cut.
        let other = save_with(&[(3200, "a red potato", (-1, 0, 1))], &[]);
        let mut disagree = Evidence::default();
        disagree.add(&save);
        disagree.add(&other);
        let m = mend(damaged, &cut, &disagree).unwrap();
        assert_eq!((m.back.objects_back, m.back.completed), (3, None));

        // Not even all of the fixed fields: lost, whatever the others say.
        let short = &save[..start + OBJECT_FIXED - 1];
        let cut = cut_off(short).unwrap();
        assert!(!needs_evidence(&cut));
        let m = mend(short, &cut, &agree).unwrap();
        assert_eq!((m.back.objects_back, m.back.completed), (3, None));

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
        let completed = m.back.completed.as_ref().unwrap();
        assert_eq!((m.back.objects_back, completed.from), (3, 2));
        let mut moved = objects;
        moved[2].2.0 = -1;
        assert_eq!(m.save, save_with(&moved, &[]));

        let mut other = Evidence::default();
        other.add(&save_with(&[(3200, "a potion", (-1, 0, 1))], &[]));
        assert_eq!(
            mend(damaged, &cut, &other)
                .unwrap()
                .back
                .completed
                .unwrap()
                .from,
            3
        );
    }

    #[test]
    fn what_came_back_in_words() {
        let back = |were, objects_back, from: Option<usize>, aliases_were, aliases_back| {
            Back {
                objects_were: were,
                objects_back,
                completed: from.map(|from| Completed {
                    short: "a scroll of recall".to_string(),
                    from,
                }),
                aliases_were,
                aliases_back,
            }
            .to_string()
        };
        assert_eq!(
            back(Some(67), 58, Some(919), None, 0),
            "58 of its 67 items are back, 9 items and its aliases are lost. The item that the \
             cut went through, a scroll of recall, is completed from the 919 whole ones like it"
        );
        assert_eq!(
            back(Some(48), 45, Some(1), None, 0),
            "45 of its 48 items are back, 3 items and its aliases are lost. The item that the \
             cut went through, a scroll of recall, is completed from the 1 whole one like it"
        );
        assert_eq!(
            back(Some(3), 2, None, None, 0),
            "2 of its 3 items are back, 1 item and its aliases are lost"
        );
        assert_eq!(
            back(Some(2), 2, Some(4), None, 0),
            "all 2 of its items are back, its aliases are lost. The item that the cut went \
             through, a scroll of recall, is completed from the 4 whole ones like it"
        );
        assert_eq!(
            back(Some(1), 0, None, None, 0),
            "its 1 item and aliases are lost"
        );
        assert_eq!(
            back(None, 0, None, None, 0),
            "its items and aliases are lost"
        );
        assert_eq!(
            back(Some(5), 5, None, Some(Some(3)), 2),
            "all 5 of its items are back, 1 of its 3 aliases are lost"
        );
        assert_eq!(
            back(Some(1), 1, None, Some(Some(1)), 0),
            "its 1 item is back, its aliases are lost"
        );
        assert_eq!(
            back(Some(0), 0, None, Some(None), 0),
            "it had no items, its aliases are lost"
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
