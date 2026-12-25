//! `tw check-saves` against saves written by an independent encoder (src/save.rs).

use conformance::save::{Role, Save, encodable, saves, size};
use ephyra::prelude::*;
use ephyra::{BoxGen, check_shrinker, gens};
use tw::mend::{Cut, Through};
use tw::saves::check as tw_check;

use crate::{cover, reaches};

#[test]
fn generator_and_shrinker_hold() {
    check_shrinker(
        &Config::default().tests(400).name("save_shrinker"),
        saves(),
        encodable,
        size,
    )
    .assert_passed();
}

/// Both readers accept what the encoder writes, and the full decoder gets every value back.
#[test]
fn generated_saves_are_exact() {
    reaches(&[], 5_000, saves(), |save: Save| {
        let bytes = save.encode();
        assert_eq!(tw_check(&bytes), Ok(()));
        assert_eq!(Save::decode(&bytes).as_ref(), Ok(&save));
    });
}

/// A file cut short anywhere is reported: `maxx` and `krin` in the original data are such.
#[test]
fn every_truncation_is_reported() {
    reaches(&[], 5_000, cut_saves(), |input: (Save, u64)| {
        let (save, at) = input;
        let bytes = save.encode();
        let cut = (at % bytes.len() as u64) as usize;
        assert!(
            tw_check(&bytes[..cut]).is_err(),
            "accepted when cut to {cut} of {} bytes",
            bytes.len()
        );
    });
}

/// Cut short after its player section, a file is mended by `tw` to the same character with
/// the items and aliases before the cut, as the independent decoder reads it. Cut inside the
/// player section, it is not mended.
#[test]
fn a_cut_save_is_mended_to_what_came_before_the_cut() {
    let outcomes = [
        "cut in the player section",
        "cut before the items",
        "cut in an item",
        "cut in an item that comes back whole",
        "cut before the aliases",
        "cut in the aliases",
    ];
    reaches(&outcomes, 5_000, cut_saves(), |(save, at)| mend(&save, at));
}

fn mend(save: &Save, at: u64) {
    let bytes = save.encode();
    let cut = &bytes[..(at % bytes.len() as u64) as usize];
    let with = |objects: usize, aliases: usize| with(save, objects, aliases);
    let objects_end = |n: usize| objects_end(save, n);
    let found = tw::saves::cut_off(cut);
    cover(found.is_none(), "cut in the player section");
    let Some(found) = found else {
        assert!(
            cut.len() < objects_end(0) - 2,
            "not mended when cut to {}",
            cut.len()
        );
        return;
    };
    assert!(
        cut.len() >= objects_end(0) - 2,
        "mended when cut to {}",
        cut.len()
    );
    let mending = match tw::mend::mend(cut, &found, &tw::mend::Evidence::default()) {
        Ok(mending) => mending,
        Err(refused) => {
            // The item that comes back needs a number above that of every whole one.
            assert_eq!(refused, tw::mend::Refused::NoItemNumber);
            let whole = (0..save.objects.len()).take_while(|&n| objects_end(n + 1) <= cut.len());
            let highest = whole.map(|n| save.objects[n].ident).max();
            assert_eq!(highest, Some(i16::MAX), "refused when cut to {}", cut.len());
            return;
        }
    };
    let mended = Save::decode(mending.bytes()).expect("the second reader reads it");
    let said = mending.into_cut();
    let completed = matches!(
        said,
        Cut::InItems {
            through: Through::Completed { .. },
            ..
        }
    );
    cover(completed, "cut in an item that comes back whole");
    for (is_it, outcome) in [
        (matches!(said, Cut::BeforeItems), "cut before the items"),
        (matches!(said, Cut::InItems { .. }), "cut in an item"),
        (
            matches!(said, Cut::BeforeAliases { .. }),
            "cut before the aliases",
        ),
        (matches!(said, Cut::InAliases { .. }), "cut in the aliases"),
    ] {
        cover(is_it, outcome);
    }

    // Every whole item, and every whole alias if the cut was in the aliases. None if the cut
    // came before the number of items.
    let all = save.objects.len();
    let kept = (0..=all)
        .rev()
        .find(|&n| objects_end(n) <= cut.len())
        .unwrap_or(0);
    let in_aliases = kept == all && cut.len() > objects_end(all);
    let aliases = if in_aliases {
        let aliases_end = |n: usize| with(all, n).encode().len();
        (0..=save.aliases.len())
            .rev()
            .find(|&n| aliases_end(n) <= cut.len())
            .unwrap()
    } else {
        0
    };
    let mut expected = with(kept, aliases);
    // The item that the cut went through, if this save alone completes it.
    if completed {
        let mut item = save.objects[kept].clone();
        let next = save.objects[..kept]
            .iter()
            .map(|o| o.ident)
            .max()
            .unwrap_or(0)
            + 1;
        (item.position, item.owner, item.ident) = (-1, 0, next);
        expected.objects.push(item);
    }
    assert!(
        mended == expected,
        "cut to {} of {}",
        cut.len(),
        bytes.len()
    );
    // And what `tw` says came back is what did, of what there was.
    let (items, were) = (expected.objects.len(), save.objects.len());
    let back = match said {
        Cut::BeforeItems => (0, None, 0, None),
        Cut::InItems { were, whole, .. } => {
            let back = usize::from(whole) + usize::from(completed);
            (back, Some(usize::from(were)), 0, None)
        }
        Cut::BeforeAliases { items } => (usize::from(items), Some(were), 0, None),
        Cut::InAliases { items, were, whole } => {
            let aliases = (usize::from(whole), Some(usize::from(were)));
            (
                usize::from(items),
                Some(save.objects.len()),
                aliases.0,
                aliases.1,
            )
        }
    };
    let items_were = (cut.len() >= objects_end(0)).then_some(were);
    let in_items = items_were.is_some() && kept < were;
    let aliases_were = in_aliases.then_some(save.aliases.len());
    assert_eq!(back, (items, items_were, aliases, aliases_were));
    assert_eq!(matches!(said, Cut::InItems { .. }), in_items);
}

/// `save` with only its first items and aliases.
fn with(save: &Save, objects: usize, aliases: usize) -> Save {
    Save {
        objects: save.objects[..objects].to_vec(),
        aliases: save.aliases[..aliases].to_vec(),
        ..save.clone()
    }
}

/// Where the items start in the file, or where the first `n` of them end.
fn objects_end(save: &Save, n: usize) -> usize {
    with(save, n, 0).encode().len() - 1
}

/// A save and where to cut it. A cut just anywhere hardly ever falls between two parts, or into
/// an item that the save has twice, so some of the cases are made for that.
fn cut_saves() -> BoxGen<(Save, u64)> {
    let anywhere = gens::int(0u64..=u64::MAX);
    (saves(), anywhere, gens::int(0u8..=9))
        .map(|(mut save, at, case)| {
            let all = save.objects.len();
            let at = match case {
                0 => objects_end(&save, 0) as u64 - 1 - at % 2,
                1 => objects_end(&save, all) as u64,
                2 if all > 0 => {
                    save.objects.push(save.objects[all - 1].clone());
                    let start = objects_end(&save, all);
                    let len = objects_end(&save, all + 1) - start;
                    start as u64 + at % len as u64
                }
                _ => at,
            };
            (save, at)
        })
        .boxed()
}

fn corruptions() -> BoxGen<(Save, u64, i64)> {
    (
        saves(),
        gens::int(0u64..=u64::MAX),
        gens::int(1i64..=i64::MAX),
    )
        .boxed()
}

/// Changing one length, count or header field to any other value is reported, because the
/// sections then no longer meet the header offsets. A changed plain value is still a save
/// (nothing in the format could tell), so for those the check only has to stay calm.
///
/// `tw` may only miss a length change that by chance re-parses to exactly the same offsets.
/// The independent decoder must then agree that the file is well formed.
#[test]
fn a_corrupted_field_is_reported() {
    let outcomes = ["a value", "a length or a count", "a header"];
    reaches(&outcomes, 3_000, corruptions(), |(save, which, delta)| {
        corrupt(&save, which, delta);
    });
}

fn corrupt(save: &Save, which: u64, delta: i64) {
    let (mut bytes, fields) = save.encode_with_fields();
    let fields: Vec<_> = fields.into_iter().filter(|f| f.len > 0).collect();
    let field = &fields[(which % fields.len() as u64) as usize];
    let plain = field.role == Role::Value;
    let header = field.role == Role::Header;
    cover(plain, "a value");
    cover(header, "a header");
    cover(!plain && !header, "a length or a count");
    let raw = &mut bytes[field.start..field.start + field.len];
    if field.role == Role::Value {
        let i = (delta as usize) % raw.len();
        raw[i] ^= (delta as u8) | 1;
        assert_eq!(
            tw_check(&bytes),
            Ok(()),
            "a plain value ({}) broke the layout",
            field.name
        );
        return;
    }
    let mut wide = [0u8; 8];
    wide[..raw.len()].copy_from_slice(raw);
    let old = u64::from_le_bytes(wide);
    let modulus = 1u64 << (8 * raw.len());
    let new = (old + 1 + (delta as u64) % (modulus - 1)) % modulus;
    assert_ne!(new, old);
    raw.copy_from_slice(&new.to_le_bytes()[..field.len]);

    let accepted = tw_check(&bytes).is_ok();
    ephyra::classify(accepted, "still well formed");
    if accepted {
        assert_ne!(field.role, Role::Header, "accepted a wrong {}", field.name);
        assert!(
            Save::decode(&bytes).is_ok(),
            "accepted a wrong {} the decoder refuses",
            field.name
        );
    }
}

/// Damage up to three bytes anywhere. Whatever comes out, both readers must agree on
/// whether it is still a save.
#[test]
fn both_readers_agree_on_damaged_files() {
    let outcomes = ["still a save", "no save any more"];
    reaches(&outcomes, 3_000, damaged(), |(save, damage)| {
        read_damaged(&save, damage);
    });
}

fn read_damaged(save: &Save, damage: Vec<(u64, u8)>) {
    let mut bytes = save.encode();
    let len = bytes.len() as u64;
    for (at, value) in damage {
        // Half of the damage goes to the header and the first lengths, where it matters most.
        let at = if at % 2 == 0 {
            at / 2 % len.min(200)
        } else {
            at / 2 % len
        };
        bytes[at as usize] = value;
    }
    let (tw, ours) = (tw_check(&bytes), Save::decode(&bytes));
    cover(tw.is_ok(), "still a save");
    cover(tw.is_err(), "no save any more");
    assert_eq!(
        tw.is_ok(),
        ours.is_ok(),
        "tw: {tw:?}, independent reader: {:?}",
        ours.err()
    );
}

fn damaged() -> BoxGen<(Save, Vec<(u64, u8)>)> {
    let damage = (gens::int(0u64..=u64::MAX), gens::int(0u8..=255));
    (saves(), gens::vec(damage).len(1..=3)).boxed()
}
