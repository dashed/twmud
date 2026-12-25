//! What hit points make of a position: `update_pos` in fight.c.

use rules_bridge::rules_position;

unsafe extern "C" {
    fn cpp_position(position: i32, hit_points: i32, paralysed: bool, mounted: bool) -> i32;
}

fn is_the_same(rule: impl Fn(i32, i32, i32, i32) -> i32) {
    // The number that the server keeps has 8 bits. `rules_position` refuses those below 0, which
    // nobody has. Some monsters have 10, which is no position.
    let position = kani::any::<i8>().into();
    kani::assume(position >= 0);
    let (hit_points, paralysed, mounted) = (kani::any(), kani::any(), kani::any());
    let there = unsafe { cpp_position(position, hit_points, paralysed, mounted) };
    let here = rule(position, hit_points, paralysed.into(), mounted.into());
    assert!(here == there);
    kani::cover!(position > 9 && here == position, "no position, and kept");
    kani::cover!(here == 3 && paralysed && hit_points > 0, "paralysed");
    kani::cover!(here == 9 && position < 9, "back on a mount");
}

#[kani::proof]
fn every_position_is_the_same() {
    is_the_same(|a, b, c, d| rules_position(a, b, c, d));
}

#[kani::proof]
#[kani::should_panic]
fn one_wrong_number_here_is_noticed() {
    is_the_same(|a, b, c, d| match b {
        1_000_003 => 8,
        _ => rules_position(a, b, c, d),
    });
}
