//! What must be true of flags and directions, for every number that a file can have. Only Kani
//! compiles this: see conformance/prove.sh.

use super::flags::*;
use super::number::Direction;

/// Two sets of flags and one bit, all of them any: what is true of that bit is true of each.
macro_rules! flags_are_sets_of_bits {
    ($($proof:ident $set:ident $number:ty;)*) => {$(
        #[kani::proof]
        fn $proof() {
            let (a, b) = ($set(kani::any::<$number>()), $set(kani::any::<$number>()));
            let bit: u32 = kani::any();
            kani::assume(bit < <$number>::BITS);
            let is_in = |set: $set| (set.0 >> bit) & 1 == 1;

            assert!(is_in(a.with(b)) == (is_in(a) || is_in(b)));
            assert!(is_in(a.without(b)) == (is_in(a) && !is_in(b)));
            if is_in(a) && is_in(b) {
                assert!(a.has(b));
            }
            // If it has some of them, it is another set without them, and otherwise the same.
            assert!(a.has(b) == (a.without(b) != a));

            kani::cover!(a.has(b) && !is_in(a), "some flags in common");
            kani::cover!(!a.has(b) && a.0 != 0 && b.0 != 0, "no flag in common");
            kani::cover!(is_in(a) && bit == <$number>::BITS - 1, "the highest bit");
        }
    )*};
}

flags_are_sets_of_bits! {
    room_flags_are_sets_of_bits RoomFlags i64;
    door_flags_are_sets_of_bits DoorFlags i16;
    teleport_flags_are_sets_of_bits TeleportFlags i8;
    monster_flags_are_sets_of_bits MonsterFlags u64;
    affect_flags_are_sets_of_bits AffectFlags u64;
    more_affect_flags_are_sets_of_bits MoreAffectFlags u64;
    immunities_are_sets_of_bits Immunities u32;
    item_flags_are_sets_of_bits ItemFlags u64;
    wear_flags_are_sets_of_bits WearFlags i32;
}

/// The proofs above can fail: a flag that went through an `int` on its way, as in the server before
/// patch 0051, brings the 32 above it when it is bit 31.
#[kani::proof]
#[kani::should_panic]
fn a_flag_that_brings_others_is_noticed() {
    let with = |a: RoomFlags, b: RoomFlags| RoomFlags(a.0 | i64::from(b.0 as i32));
    let (a, b) = (RoomFlags(kani::any()), RoomFlags(kani::any()));
    let bit: u32 = kani::any();
    kani::assume(bit < i64::BITS && b.0 >> 32 == 0);
    let is_in = |set: RoomFlags| (set.0 >> bit) & 1 == 1;
    kani::cover!(is_in(b), "a flag to add");
    assert!(is_in(with(a, b)) == (is_in(a) || is_in(b)));
}

/// Six numbers are directions, and no other: the server takes 6 for a place behind its table.
#[kani::proof]
fn six_numbers_are_directions() {
    let number: i64 = kani::any();
    let direction = Direction::from_number(number);
    assert!(direction.is_some() == (0 <= number && number < 6));
    if let Some(direction) = direction {
        assert!(i64::from(direction.number()) == number);
    }
    kani::cover!(direction == Some(Direction::Down), "the last");
    kani::cover!(number == 6, "one more");
    kani::cover!(number == i64::MIN, "the lowest");
}
