//! What must be true of the lengths, places and numbers in a save, for every value. Only Kani
//! compiles this: see conformance/prove.sh.

use super::items::slot;
use super::pass::length_byte;
use super::read::end_of;
use super::text::{LongText, fitting};
use crate::slot::Slot;

/// Something is read only from within the file, and always if it is all there. The numbers are as
/// long as a computer can have them, so none of them goes round.
#[kani::proof]
fn nothing_is_read_beyond_the_end() {
    let (offset, length, all): (usize, usize, usize) = kani::any();
    let sum = offset as u128 + length as u128;
    match end_of(offset, length, all) {
        Some(end) => assert!(end as u128 == sum && end <= all),
        None => assert!(sum > all as u128),
    }
    kani::cover!(end_of(offset, length, all).is_some());
    kani::cover!(sum > usize::MAX as u128);
}

/// Adding first and looking later would read from the beginning again.
#[kani::proof]
#[kani::should_panic]
fn a_sum_that_goes_round_is_no_place() {
    let (offset, length, all): (usize, usize, usize) = kani::any();
    let end = offset.wrapping_add(length);
    kani::cover!(end <= all);
    if end <= all {
        assert!(offset <= all);
    }
}

/// The byte before a long text says how long it is, or that two more do, and never both.
#[kani::proof]
fn a_length_is_said_once() {
    let length: usize = kani::any();
    kani::assume(length <= LongText::MOST);
    let byte = usize::from(length_byte(length));
    assert!(if length < 255 {
        byte == length
    } else {
        byte == 255
    });
    // And the two bytes are enough.
    assert!(usize::from(length as u16) == length);
    kani::cover!(length == 254);
    kani::cover!(length == 255);
}

/// What is kept of a text has no byte 0 and is not too long, and nothing more could be kept.
#[kani::proof]
#[kani::unwind(8)]
fn a_text_keeps_all_that_fits() {
    let bytes: [u8; 6] = kani::any();
    let most: usize = kani::any();
    kani::assume(most <= 7);
    let kept = fitting(&bytes, most);
    assert!(kept <= most && kept <= bytes.len());
    for byte in &bytes[..kept] {
        assert!(*byte != 0);
    }
    assert!(kept == most || kept == bytes.len() || bytes[kept] == 0);
    kani::cover!(kept == 3 && most == 7);
    kani::cover!(kept == most && most == 2);
}

/// Each of the 65,536 numbers is one of the 19 places, or none.
#[kani::proof]
fn a_place_has_one_number() {
    let number: i16 = kani::any();
    match slot(number) {
        Some(slot) => assert!((0..19).contains(&number) && slot.number() as i16 == number),
        None => assert!(!(0..19).contains(&number)),
    }
    kani::cover!(slot(number) == Some(Slot::Loaded));
}
