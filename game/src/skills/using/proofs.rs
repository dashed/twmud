//! What Kani proves for every value: `conformance/prove.sh`.

use super::{Mana, Refusal, User};
use crate::class::{ClassSet, Classes, Levels};
use crate::skills::{Known, Modifiers, Targets, Terms};
use rules::position::Position;

/// Of any skill that there could be, not only those of the table: whoever may use it knows it, is
/// under nobody's charm but a god's, starts no fight in a peaceful room, and has all the mana that
/// it can cost. So nobody is left with less than nothing, but for whoever pays twice: they are asked
/// for the price once, and can lack the second. And whoever may not use it lacks one of these.
#[kani::proof]
fn whoever_may_use_a_skill_can_pay_for_it() {
    let terms = Terms {
        name: "",
        wait: 0,
        position: Position::Standing,
        mana: kani::any(),
        targets: Targets(kani::any()),
        modifiers: Modifiers(0),
        learning: 0,
        is_cast: false,
        levels: Levels(kani::any()),
    };
    let user = User {
        is_charmed: kani::any(),
        is_a_gods: kani::any(),
        is_a_monsters: kani::any(),
        classes: Classes {
            set: ClassSet(kani::any()),
            levels: Levels(kani::any()),
        },
        mana: kani::any(),
        in_peace: kani::any(),
    };
    let known: Known = kani::any();
    let (mana, asked): (Mana, i32) = (kani::any(), terms.mana.into());
    let price = mana.of(&terms);
    let lacks = if mana == Mana::Twice { asked } else { 0 };
    assert!((0..=asked + lacks).contains(&price));

    let is_violent = terms.targets.has(Targets::VIOLENT);
    let is_free = !user.is_charmed || user.is_a_gods;
    let has_level = user.is_a_monsters || user.classes.levels.reach(&terms.levels);
    let has_mana = user.mana >= asked;
    let may = user.may_use(&terms, known);
    let all = is_free && known.0 > 0 && has_level && !(is_violent && user.in_peace) && has_mana;
    assert!(may.is_ok() == all);
    assert!(may.is_err() || user.mana - price >= -lacks);
    kani::cover!(may == Err(Refusal::Lost));
    kani::cover!(may == Err(Refusal::InPeace));
    kani::cover!(may == Err(Refusal::NoMana) && user.mana >= 0);
    kani::cover!(may.is_ok() && price > 0 && user.mana == price);
    kani::cover!(may.is_ok() && user.mana < price);
}
