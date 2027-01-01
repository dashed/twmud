//! What somebody gains for a kill when fighting alone: the solo cap in `DamageEpilog` (fight.c).

use rules::experience::alone;

unsafe extern "C" {
    fn cpp_alone(worth: i64) -> i32;
}

fn solo_cap_is_the_same(rule: impl Fn(i64) -> i32) {
    let worth: i64 = kani::any();
    let ours = rule(worth);
    if worth >= 0 {
        let theirs = unsafe { cpp_alone(worth) };
        assert!(ours == theirs);
    } else {
        assert!(ours == 0);
    }
    kani::cover!(worth < 0, "negative worth");
    kani::cover!(worth == 0, "worthless kill");
    kani::cover!(0 < worth && worth < 250_000, "below the cap");
    kani::cover!(worth == 250_000, "at the cap");
    kani::cover!(worth > i32::MAX as i64, "above signed int");
}

#[kani::proof]
fn solo_kill_cap_is_the_same() {
    solo_cap_is_the_same(alone);
}

#[kani::proof]
#[kani::should_panic]
fn higher_solo_cap_here_is_noticed() {
    solo_cap_is_the_same(|worth| {
        if worth == 250_001 {
            250_001
        } else {
            alone(worth)
        }
    });
}
