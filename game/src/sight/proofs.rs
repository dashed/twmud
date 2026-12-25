//! What must be true of who sees whom, whatever the two are like and however dark it is. Only Kani
//! compiles this: see conformance/prove.sh.

use super::*;

fn any_rank() -> Rank {
    Rank {
        trust: Trust::from_number(kani::any()),
        sees_everybody: kani::any(),
        unseen_below: kani::any(),
        sees_unseen: kani::any(),
        masked: kani::any(),
        stealthy: kani::any(),
        brujah: kani::any(),
        pure_thief: kani::any(),
        pure_psionicist: kani::any(),
    }
}

fn any_looks() -> Looks {
    let level: u8 = kani::any();
    Looks {
        rank: any_rank(),
        immortal: kani::any(),
        blind: kani::any(),
        great_sight: kani::any(),
        true_sight: kani::any(),
        infravision: kani::any(),
        hidden: kani::any(),
        invisible: kani::any(),
        detects_invisible: kani::any(),
        level: level.into(),
    }
}

fn any_light() -> Light {
    Light {
        always_dark: kani::any(),
        night: kani::any(),
        lit: kani::any(),
    }
}

/// Where one sees who is there, one sees what lies there.
#[kani::proof]
fn whoever_sees_people_sees_things() {
    let light = any_light();
    assert!(!light.shows_people() || light.shows_items());
    kani::cover!(light.shows_items() && !light.shows_people(), "things alone");
}

/// No mortal sees whom only gods may see, in the dark, or without eyes. A god sees everybody but
/// those above them.
#[kani::proof]
fn some_are_never_seen_and_some_always() {
    let (viewer, other) = (any_looks(), any_looks());
    let (light, others) = (any_light(), any_light());
    let seen = sees(&viewer, Some(light), &other, Some(others));
    let below = other.rank.unseen_below;
    let is_above = viewer.rank.trust < below && viewer.rank.sees_unseen < below;
    if viewer.rank.sees_everybody {
        assert!(seen);
    } else if is_above {
        assert!(!seen);
    } else if viewer.immortal {
        assert!(seen);
    } else if viewer.blind || other.rank.masked {
        assert!(!seen);
    }
    let special = viewer.great_sight || viewer.true_sight || viewer.infravision;
    let mortal = !viewer.rank.sees_everybody && !viewer.immortal;
    if mortal && !special && !(light.shows_people() && others.shows_people()) {
        assert!(!seen);
    }
    kani::cover!(
        mortal && seen && !light.shows_people(),
        "a mortal who sees in the dark"
    );
    kani::cover!(
        mortal && seen && other.hidden,
        "a mortal who sees somebody hidden"
    );
    kani::cover!(viewer.immortal && !seen, "somebody unseen by a god");
}

/// Whoever gets better eyes or more light sees nobody less, and whoever hides, is invisible or is
/// masked is not seen by more.
#[kani::proof]
fn better_eyes_see_no_less() {
    let (viewer, other) = (any_looks(), any_looks());
    let (light, others) = (any_light(), any_light());
    let better = Looks {
        great_sight: viewer.great_sight || kani::any(),
        true_sight: viewer.true_sight || kani::any(),
        infravision: viewer.infravision || kani::any(),
        detects_invisible: viewer.detects_invisible || kani::any(),
        blind: viewer.blind && kani::any(),
        ..viewer
    };
    let lit = Light { lit: true, ..light };
    let covered = Looks {
        hidden: other.hidden || kani::any(),
        invisible: other.invisible || kani::any(),
        rank: Rank {
            masked: other.rank.masked || kani::any(),
            ..other.rank
        },
        ..other
    };
    let before = sees(&viewer, Some(light), &covered, Some(others));
    let after = sees(&better, Some(lit), &other, Some(others));
    assert!(!before || after);
    kani::cover!(after && !before, "it makes a difference");
}

/// This is not so: great sight shows a mortal nobody who hides and is a thief and nothing else.
#[kani::proof]
#[kani::should_panic]
fn great_sight_shows_everybody() {
    let (viewer, other) = (any_looks(), any_looks());
    kani::assume(
        viewer.great_sight && !viewer.blind && !other.rank.masked && other.rank.unseen_below <= 0,
    );
    kani::assume(viewer.rank.trust >= Trust::default());
    let seen = sees(&viewer, Some(any_light()), &other, Some(any_light()));
    kani::cover!(seen, "somebody is seen");
    assert!(seen);
}
