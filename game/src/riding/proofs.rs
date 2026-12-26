//! What must be true of a mount and whoever wants to ride it, whatever the two are like. Only Kani compiles
//! this: see conformance/prove.sh.

use super::*;

/// Whoever rides better, is at a higher level or has more wits is not refused more by the same mount. A
/// dragon looks at the level and the wits by halves.
#[kani::proof]
fn a_better_rider_is_not_refused_more() {
    let (beast, rider): (Beast, Rider) = (kani::any(), kani::any());
    let better = Rider {
        known: kani::any(),
        level: kani::any(),
        intelligence: kani::any(),
        wisdom: kani::any(),
        ..rider
    };
    kani::assume(better.known >= rider.known && better.level >= rider.level);
    kani::assume(better.intelligence >= rider.intelligence && better.wisdom >= rider.wisdom);
    let (before, now) = (difference(&beast, &rider), difference(&beast, &better));
    // Nobody without hit points can type mount. The rule itself gives
    // neither the rider nor a dragon any will then.
    if beast.is_dragon && beast.wounds.0.is_none() && rider.wounds.0.is_none() {
        kani::cover!(better.known > rider.known, "neither has hit points");
        assert!(before == 0 && now == 0);
    }
    let draws: i64 = kani::any();
    kani::assume((-9..=9).contains(&draws));
    let (before, now) = (Temper::of(before + draws), Temper::of(now + draws));
    kani::cover!(now < before && beast.is_dragon, "a dragon gives in");
    kani::cover!(now == Temper::Attacks, "it attacks all the same");
    assert!(now <= before);
}

/// No wound, no level and no alignment is too much for the numbers here, and a beast that is no dragon and
/// is of a low level lets everybody on who is at its level, unless they know next to nothing.
#[kani::proof]
fn a_tame_beast_lets_its_equals_on() {
    let (beast, rider): (Beast, Rider) = (kani::any(), kani::any());
    let _ = difference(&beast, &rider);
    kani::assume(!beast.is_dragon && beast.level <= 15 && rider.level >= beast.level);
    kani::assume(rider.intelligence >= 3 && rider.wisdom >= 2);
    kani::cover!(
        rider.known == 0 && rider.level == 15 && beast.level == 15,
        "an untrained rider at the last tame level"
    );
    assert!(Temper::of(difference(&beast, &rider) + 5 - 1) == Temper::StandsStill);
}
