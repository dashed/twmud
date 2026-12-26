//! The breath that can be used, for all levels, mana, powers and words up to ten bytes.

use super::{Breath, Cannot, MoreAffectFlags as Flag, choice};

#[kani::proof]
#[kani::unwind(12)]
fn the_strongest_affordable_breath_is_used() {
    check(false);
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::should_panic]
fn refusing_the_exact_price_is_noticed() {
    check(true);
}

fn check(must_have_more: bool) {
    let dragon = kani::any();
    let level = kani::any();
    let flags = Flag(kani::any());
    let charmed = kani::any();
    let bytes: [u8; 10] = kani::any();
    let word = &bytes[..kani::any_where::<usize, _>(|n| *n <= bytes.len())];
    let mana: i16 = kani::any();
    let counted = if must_have_more {
        mana.saturating_sub(1)
    } else {
        mana
    };
    let chosen = choice(dragon, level, flags, charmed, word, counted);
    let all = Flag::POISONGAS_BREATH
        .with(Flag::FROST_BREATH)
        .with(Flag::LIGHTNING_BREATH)
        .with(Flag::ACID_BREATH)
        .with(Flag::FIRE_BREATH);
    if !dragon && !flags.has(all) {
        assert!(chosen == Err(Cannot::NoBreath));
        kani::cover!(charmed);
        return;
    }
    if charmed {
        assert!(chosen == Err(Cannot::Charmed));
        kani::cover!(dragon);
        return;
    }
    let most: i16 = if dragon {
        match level {
            0..=9 => 10,
            10..=19 => 20,
            20..=29 => 30,
            30..=39 => 40,
            _ => 50,
        }
    } else {
        let (price, needs) = match word {
            b"poisongas" => (10, Flag::POISONGAS_BREATH),
            b"frost" => (20, Flag::FROST_BREATH),
            b"lightning" => (30, Flag::LIGHTNING_BREATH),
            b"acid" => (40, Flag::ACID_BREATH),
            b"fire" => (50, Flag::FIRE_BREATH),
            _ => {
                assert!(chosen == Err(Cannot::NoSuchWord));
                kani::cover!(word == b"fro");
                return;
            }
        };
        if !flags.has(needs) {
            assert!(matches!(chosen, Err(Cannot::Unknown(name)) if name.as_bytes() == word));
            kani::cover!(mana >= 50);
            return;
        }
        price
    };
    let price = most.min(mana.max(0) / 10 * 10);
    let kind = match price {
        0 => None,
        10 => Some(Breath::PoisonGas),
        20 => Some(Breath::Frost),
        30 => Some(Breath::Lightning),
        40 => Some(Breath::Acid),
        50 => Some(Breath::Fire),
        _ => unreachable!(),
    };
    assert!(
        chosen.map(|got| got.map(|one| (one.breath, one.cost))) == Ok(kind.map(|k| (k, price)))
    );
    kani::cover!(mana < 0 && kind.is_none());
    kani::cover!(dragon && level == 40 && word.is_empty() && price == 50);
    kani::cover!(!dragon && flags == Flag::ACID_BREATH && price == 30);
    kani::cover!(!dragon && price == 20 && most == 20);
    kani::cover!(!dragon && price == 10 && most == 50);
}
