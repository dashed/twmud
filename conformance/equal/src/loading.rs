//! What a zone brings. The item already counts, the monster does not.

use game::world::code::{Code, Coded, ItemKind};
use game::zones::limit::{is_item_wanted, is_monster_wanted};
use game::zones::reset::Start;

use crate::chance::Chance;

type Draws = Chance<1>;

unsafe extern "C" {
    fn cpp_item_limit(
        most: i32,
        count: i32,
        first: bool,
        kind: i8,
        level: i64,
        draws: &mut Draws,
    ) -> bool;
    fn cpp_monster_limit(most: i32, count: i32, follower: bool) -> i32;
}

fn a_reset(wrong_level: bool) {
    let (most, count, first, kind, level) = (
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
    let mut draws = Draws::up_to(100);
    let mut other = draws;
    let there = unsafe { cpp_item_limit(most, count, first, kind, level, &mut other) };
    let start = if first { Start::First } else { Start::Later };
    let item = Coded::<ItemKind>::from_number(kind);
    // A control that looks only at how high the level is in the file.
    let at = if wrong_level {
        level.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
    } else {
        level
    };
    let here = is_item_wanted(most, count, start, item, at, &mut draws);
    kani::cover!(first && most == 0 && count > 0 && there, "once at startup");
    kani::cover!(
        kind == ItemKind::Key.number() && count == most && !there,
        "the last key"
    );
    kani::cover!(most == -2 && there && other.so_many() == 0, "any number");
    kani::cover!(
        count == most && there && other.so_many() == 1,
        "the last of its kind"
    );
    kani::cover!(
        count < most && !there && other.so_many() == 1,
        "a lost draw"
    );
    let on_the_line = kind == ItemKind::Light.number()
        && count == most
        && other.so_many() == 1
        && other.drawn(0) == 85;
    kani::cover!(
        on_the_line && level == i64::from(i32::MAX) + 1 && there,
        "an item just over the signed maximum stays"
    );
    kani::cover!(
        on_the_line && level == i64::from(i32::MIN) - 1 && !there,
        "an item just below the signed minimum goes"
    );
    assert!(here == there);
    assert!(draws == other);
}

#[kani::proof]
#[kani::unwind(30)]
fn an_item_stays_after_the_same_draws() {
    a_reset(false);
}

#[kani::proof]
#[kani::should_panic]
#[kani::unwind(30)]
fn keeping_the_long_level_here_is_noticed() {
    a_reset(true);
}

#[kani::proof]
fn a_zone_tries_for_the_same_monster_and_follower() {
    let (most, count, follower) = (kani::any(), kani::any(), kani::any());
    let there = unsafe { cpp_monster_limit(most, count, follower) };
    kani::cover!(follower && count == most && there == 0, "a full group");
    kani::cover!(!follower && count < most && there == 1, "room for one");
    assert!(i32::from(is_monster_wanted(most, count)) == there);
}
