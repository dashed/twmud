//! What a piece of armor is worth where it is worn: `apply_ac` in handler.c.

use game::effects::worn::armor;
use game::world::code::{Coded, ItemKind};

unsafe extern "C" {
    fn cpp_armor(kind: i8, value: i32, place: i32) -> i32;
}

/// `MAX_WEAR` in structs.h.
const PLACES: usize = 19;
/// Three times as much does not fit an `int`, and nothing says what the server makes of it. No armor of
/// the world is worth more than some.
const FURTHEST: i32 = i32::MAX / 3;

fn is_the_same(rule: impl Fn(Coded<ItemKind>, i32, usize) -> i64) {
    let (kind, value, place): (i8, i32, usize) = (kani::any(), kani::any(), kani::any());
    kani::assume(-FURTHEST <= value && value <= FURTHEST);
    kani::assume(place < PLACES);
    let there = unsafe { cpp_armor(kind, value, place as i32) };
    assert!(rule(Coded::from_number(kind), value, place) == there.into());
    kani::cover!(value == 7 && there == 21, "around the body");
    kani::cover!(value == 7 && there == 14, "on the head or the legs");
    kani::cover!(value == 7 && there == 7, "a shield, say");
    kani::cover!(kind == 9 && value == 7 && there == 0, "around a finger");
}

#[kani::proof]
fn armor_counts_as_much() {
    is_the_same(armor);
}

#[kani::proof]
#[kani::should_panic]
fn one_wrong_place_here_is_noticed() {
    is_the_same(|kind, value, place| match place {
        11 => 0,
        _ => armor(kind, value, place),
    });
}
