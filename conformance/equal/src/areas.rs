//! The parts of a builder's plan and room file which use fixed-width numbers.
use game::gods::building::asked;

unsafe extern "C" {
    fn cpp_area(first: i64, last: i64) -> bool;
    fn cpp_planned_exit(flags: i16) -> i32;
    fn cpp_written_exit(flags: i16) -> i32;
    fn cpp_comment(n: i32, length: usize) -> usize;
}

#[kani::proof]
fn both_ends_of_an_area_belong_to_it() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    let here = asked::area(a, b);
    kani::cover!(here && a == 0 && b == 49_999, "the world");
    kani::cover!(here && a == b, "one room");
    kani::cover!(!here && b > i64::from(u32::MAX), "too far");
    assert!(here == unsafe { cpp_area(a, b) });
}

#[kani::proof]
fn the_state_and_the_saved_bits_of_each_door() {
    let flags: i16 = kani::any();
    let planned = asked::planned(flags);
    let written = asked::written(flags);
    kani::cover!(planned == -1, "no command");
    kani::cover!(planned == 0 && written != 0, "open with a flag");
    kani::cover!(planned == 1, "closed");
    kani::cover!(planned == 2 && written != flags, "closed and locked");
    assert!(planned == i64::from(unsafe { cpp_planned_exit(flags) }));
    assert!(i32::from(written) == unsafe { cpp_written_exit(flags) });
}

fn comment(wrong: bool) {
    // At most a letter, a flag, four spaces, and three signed 64-bit numbers.
    let prefix = kani::any_where(|n: &usize| *n <= 66);
    let length: usize = kani::any();
    let fits = asked::comment(prefix) + usize::from(wrong);
    let kept = length.min(fits);
    kani::cover!(kept < length, "cut");
    kani::cover!(length != 0 && kept == length, "whole");
    assert!(kept == unsafe { cpp_comment(prefix as i32, length) });
}

#[kani::proof]
fn a_comment_fills_only_the_rest_of_the_line() {
    comment(false);
}

#[kani::proof]
#[kani::should_panic]
fn one_more_byte_in_a_comment_here_is_noticed() {
    comment(true);
}
