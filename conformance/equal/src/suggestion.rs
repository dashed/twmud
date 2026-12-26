//! The commands a bard can suggest, checked against the table and search in do_suggestion.

use game::commands::CommandNumber;
use game::skills::mind::may_suggest;

unsafe extern "C" {
    fn cpp_suggest(number: i32) -> i32;
}

/// The table ends with 10000 and has zero-filled slots after that. No command has
/// either number. The comparison of all command names also checks that range.
#[kani::proof]
#[kani::unwind(280)]
fn the_bard_can_suggest_the_same_commands() {
    let number: u16 = kani::any();
    kani::assume((1..10_000).contains(&number));
    let there = unsafe { cpp_suggest(i32::from(number)) } != 0;
    assert!(may_suggest(CommandNumber(number)) == there);
    kani::cover!(there && number == 487);
    kani::cover!(!there && number == 488);
}
