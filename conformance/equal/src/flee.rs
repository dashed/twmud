//! What a player loses who runs away from a fight: `do_flee` in act.offensive.c, with `GetSecMaxLev` and
//! `GetThirdMaxLev` in multiclass.c, each of which is one place off.
//!
//! `do_flee` decides and does in one. Here nothing holds the player back, and the first way that they
//! look is open. What happens in every other case is compared.

use game::attacking::loss;
use game::class::Levels;

unsafe extern "C" {
    fn cpp_loss(own: &[u8; 11], theirs: &[u8; 11]) -> i32;
}

fn is_the_same(rule: impl Fn(Levels, Levels) -> i32) {
    let (own, theirs): ([u8; 11], [u8; 11]) = (kani::any(), kani::any());
    let there = unsafe { cpp_loss(&own, &theirs) };
    assert!(rule(Levels(own), Levels(theirs)) == there);
    kani::cover!(there > 0, "it costs something");
    kani::cover!(there == 0 && own[0] > 3, "whom they fight is better");
}

#[kani::proof]
#[kani::unwind(13)]
fn it_costs_as_much_to_run_away() {
    is_the_same(loss);
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn one_wrong_level_here_is_noticed() {
    is_the_same(|own, theirs| match own.0.iter().max() {
        Some(3) => 9,
        _ => loss(own, theirs),
    });
}
