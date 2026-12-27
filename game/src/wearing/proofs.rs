//! What must be true of where things go, whatever they are and whatever somebody has on already. Only
//! Kani compiles this: see conformance/prove.sh.

use super::*;

/// Neither of the two dice fields can be lost when weapons are compared.
#[kani::proof]
fn the_measure_keeps_both_dice_fields() {
    let values: [i32; 4] = kani::any();
    let weapon = measure(Some(ItemKind::Weapon), values);
    let armor = measure(Some(ItemKind::Armor), values);
    kani::cover!(
        values[1].checked_add(values[2]).is_none() && values[1] > 0,
        "above an int"
    );
    kani::cover!(
        values[1].checked_add(values[2]).is_none() && values[1] < 0,
        "below an int"
    );
    kani::cover!(
        values[1] > 0 && values[2] > 0 && values[1] != values[2],
        "different dice fields"
    );
    assert!(weapon.is_some_and(|sum| sum - i64::from(values[1]) == i64::from(values[2])));
    assert!(armor == Some(i64::from(values[0])));
    assert!(measure(Some(ItemKind::FireWeapon), values).is_none());
}

fn any_thing() -> Thing {
    Thing {
        wear: WearFlags(kani::any()),
        weight: kani::any(),
        needs_two_hands: kani::any(),
    }
}

/// Somebody with four hands, or with extra arms. What they wield with both hands is something that
/// they wield, and then they hold nothing else.
fn any_wearer() -> Wearer {
    // Not any(), which is a loop: so the longest one left is over the slots of a part.
    let slots: u32 = kani::any();
    let has = |slot: u8| slots >> slot & 1 == 1;
    #[rustfmt::skip]
    let has = [
        has(0), has(1), has(2), has(3), has(4), has(5), has(6), has(7), has(8), has(9),
        has(10), has(11), has(12), has(13), has(14), has(15), has(16), has(17), has(18),
    ];
    let who = Wearer {
        has,
        wields_with_both: kani::any(),
        hands: kani::any(),
        heaviest: kani::any(),
        is_monk: kani::any(),
    };
    kani::assume(4 <= who.hands && who.hands <= 6);
    kani::assume(is_in_order(&who));
    who
}

fn is_in_order(who: &Wearer) -> bool {
    !who.wields_with_both || who.has(Slot::Wielded) && !who.has(Slot::Held)
}

/// Nothing goes where something is, or where it does not belong, and what goes somewhere leaves
/// whoever has it in order for the next: nobody holds anything beside a two-handed weapon.
#[kani::proof]
#[kani::unwind(4)]
fn each_thing_goes_to_a_free_place_of_its_own() {
    let (part, thing, mut who) = (kani::any::<Part>(), any_thing(), any_wearer());
    let Ok(slot) = goes(part, &thing, &who) else {
        return;
    };
    assert!(!who.has(slot) && part.slots().contains(&slot));
    let is_for_it = part.takes(thing.wear);
    assert!(is_for_it || part == Part::Held && Part::Wielded.takes(thing.wear));
    who.has[slot.number()] = true;
    if slot == Slot::Wielded {
        who.wields_with_both = thing.needs_two_hands;
    }
    assert!(is_in_order(&who));
    kani::cover!(who.wields_with_both && who.full_hands() == 4);
    kani::cover!(!is_for_it);
    kani::cover!(slot == Slot::RightWrist);
}

/// With nothing on, somebody who is strong enough can wear everything where it belongs, but for a
/// monk with a weapon.
#[kani::proof]
#[kani::unwind(4)]
fn an_empty_body_takes_everything() {
    let (part, thing) = (kani::any::<Part>(), any_thing());
    let who = Wearer {
        has: [false; Slot::ALL.len()],
        wields_with_both: false,
        ..any_wearer()
    };
    kani::assume(part.takes(thing.wear) && thing.weight <= who.heaviest);
    let is_kept = match part {
        Part::Wielded => who.is_monk,
        Part::Held => thing.needs_two_hands,
        _ => false,
    };
    assert!(goes(part, &thing, &who).is_err() == is_kept);
    kani::cover!(is_kept && part == Part::Wielded);
    kani::cover!(!is_kept && part == Part::Held);
}

/// Nobody lacks a hand for something that has a free place, unless they wield something with both and
/// can hold nothing else. So extra arms hold nothing that four hands would not: only what is read can
/// differ. The server gives everybody four hands, and there are four places for what is in them.
#[kani::proof]
#[kani::unwind(4)]
fn four_hands_are_enough_for_every_place() {
    let who = any_wearer();
    let part = kani::any::<Part>();
    kani::assume(matches!(
        part,
        Part::Light | Part::Shield | Part::Wielded | Part::Held
    ));
    let is_taken = part.slots().iter().all(|slot| who.has(*slot));
    let is_refused = part == Part::Held && who.wields_with_both;
    assert!(is_taken || is_refused || who.full_hands() < 4);
    kani::cover!(!is_taken && who.full_hands() == 3);
    kani::cover!(is_refused && !is_taken && who.full_hands() == 4);
}

/// A class can use an item unless its flag refuses it, or the item is made for others alone. Somebody
/// of several classes is refused only if all of them are.
#[kani::proof]
fn one_class_that_may_is_enough() {
    let (flags, classes) = (ItemFlags(kani::any()), ClassSet(kani::any()));
    // Appraise uses IsRestricted even for a pure item. Read ITEM_ANTI_* in the
    // order of the CLASS_* bits in structs.h, independently of marked().
    let mut mask = 0u16;
    for (class, mark) in [13, 12, 15, 14, 17, 18, 19, 20, 30, 27, 26]
        .into_iter()
        .enumerate()
    {
        mask |= (((flags.0 >> mark) & 1) as u16) << class;
    }
    let barred = restricted(flags, classes);
    let unmarked = (mask & classes.0) ^ classes.0;
    assert_eq!(barred, unmarked & 0x7ff == 0);
    kani::cover!(barred && classes.0 & 0x7ff == 0);
    let class = kani::any::<Class>();
    if !classes.has(class) {
        return;
    }
    let is_made_for_one = flags.has(ItemFlags::PURE_CLASS);
    let is_player = kani::any();
    let all = is_theirs(flags, classes, is_player).is_ok();
    let alone = is_theirs(flags, ClassSet::of(class), is_player).is_ok();
    let ordinary = flags.without(ItemFlags::PURE_CLASS);
    assert!(barred == is_theirs(ordinary, classes, true).is_err());
    kani::cover!(is_made_for_one && barred && all);
    kani::cover!(is_made_for_one && !barred && !all);
    if is_made_for_one {
        // Somebody of two classes is not of one alone.
        assert!(!all || classes == ClassSet::of(class));
    } else {
        assert!(!alone || all);
        assert!(is_player || all);
    }
    kani::cover!(!alone && all && !is_made_for_one);
    kani::cover!(!all && !is_made_for_one);
    kani::cover!(all && is_made_for_one);
}
