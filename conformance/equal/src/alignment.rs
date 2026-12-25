//! Where somebody stands after a kill: `change_alignment` and `lean` in fight.c.

use rules::morals::after_a_kill;

unsafe extern "C" {
    fn cpp_alignment(own: i32, of_the_dead: i32, paladin: bool) -> i32;
}

/// The file of a player or of a monster can have any number. The server adds before it looks at the
/// limits, and further out the sum does not fit an `int`, so that nothing says what it does. Nobody gets
/// further than 1,000 by playing.
const FURTHEST: i32 = 2_000_000_000;

fn is_the_same(rule: impl Fn(i32, i32, bool) -> i32) {
    let (own, dead, paladin): (i32, i32, bool) = (kani::any(), kani::any(), kani::any());
    kani::assume(-FURTHEST <= own && own <= FURTHEST);
    let there = unsafe { cpp_alignment(own, dead, paladin) };
    assert!(rule(own, dead, paladin) == there);
    kani::cover!(there == 1000 && own < 1000, "as good as one gets");
    kani::cover!(there == -1000 && own > -1000, "as evil as one gets");
    kani::cover!(
        paladin && there == own + 12,
        "three times as much for a paladin"
    );
    kani::cover!(own > 1000 && there == 1000, "came from further out");
}

#[kani::proof]
fn a_kill_moves_the_same_way() {
    is_the_same(after_a_kill);
}

#[kani::proof]
#[kani::should_panic]
fn one_wrong_dead_here_is_noticed() {
    is_the_same(|own, dead, paladin| match dead {
        -350 => own,
        _ => after_a_kill(own, dead, paladin),
    });
}
