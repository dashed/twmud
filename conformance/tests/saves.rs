//! `tw check-saves` against saves written by an independent encoder (src/save.rs).

use conformance::save::{Role, Save, encodable, saves, size};
use conformance::tw::saves::check as tw_check;
use ephyra::prelude::*;
use ephyra::{BoxGen, check_shrinker, gens};

#[test]
fn generator_and_shrinker_hold() {
    check_shrinker(
        &Config::default().tests(2_000).name("save_shrinker"),
        saves(),
        encodable,
        size,
    )
    .assert_passed();
}

/// Both readers accept what the encoder writes, and the full decoder gets every value back.
#[ephyra::test(gen = saves(), tests = 20_000)]
fn generated_saves_are_exact(save: Save) {
    let bytes = save.encode();
    assert_eq!(tw_check(&bytes), Ok(()));
    assert_eq!(Save::decode(&bytes).as_ref(), Ok(&save));
}

/// A file cut short anywhere is reported: `maxx` and `krin` in the original data are such.
#[ephyra::test(gen = cut_saves(), tests = 20_000)]
fn every_truncation_is_reported(input: (Save, u64)) {
    let (save, at) = input;
    let bytes = save.encode();
    let cut = (at % bytes.len() as u64) as usize;
    assert!(
        tw_check(&bytes[..cut]).is_err(),
        "accepted when cut to {cut} of {} bytes",
        bytes.len()
    );
}

fn cut_saves() -> BoxGen<(Save, u64)> {
    (saves(), gens::int(0u64..=u64::MAX)).boxed()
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
#[ephyra::test(gen = corruptions(), tests = 15_000)]
fn a_corrupted_field_is_reported(input: (Save, u64, i64)) {
    let (save, which, delta) = input;
    let (mut bytes, fields) = save.encode_with_fields();
    let fields: Vec<_> = fields.into_iter().filter(|f| f.len > 0).collect();
    let field = &fields[(which % fields.len() as u64) as usize];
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
#[ephyra::test(gen = damaged(), tests = 15_000)]
fn both_readers_agree_on_damaged_files(input: (Save, Vec<(u64, u8)>)) {
    let (save, damage) = input;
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
    ephyra::classify(tw.is_ok(), "still a save");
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
