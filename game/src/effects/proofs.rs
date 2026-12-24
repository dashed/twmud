//! How long an effect lasts, for every number that it can have. `spec/effects.spock` has only a last
//! hour and those before it: these say that it is as many hours as the effect says. Only Kani
//! compiles this: see conformance/prove.sh.

use super::change::Change;
use super::lasting::{Caster, Effect, Lasts};
use super::numbers::Strength;
use super::{Effects, LONGEST_ABSENCE};

/// Any effect that charms nobody.
fn any_effect(lasts: Lasts) -> Effect {
    let effect = Effect {
        of: kani::any(),
        left: kani::any(),
        change: Change {
            on: kani::any(),
            by: kani::any(),
            flags: kani::any(),
        },
        lasts,
        bonus: kani::any(),
        caster: None,
    };
    kani::assume(!effect.charms());
    effect
}

fn any_caster() -> Option<Caster> {
    kani::any::<bool>().then(|| Caster {
        mana: kani::any(),
        is_near: kani::any(),
    })
}

/// Each hour takes one from those that are left, and the one after the last ends it. So one of 5
/// hours ends when the sixth is over, by induction.
#[kani::proof]
fn it_ends_after_its_hours() {
    let before = any_effect(Lasts::Hours);
    kani::assume(before.left >= 0);
    let mut effect = before;
    let passed = effect.hour(any_caster(), |_| kani::any());
    assert!(passed.paid == 0);
    assert!(passed.ends == (before.left == 0));
    assert!(i32::from(effect.left) == i32::from(before.left) - 1);
    kani::cover!(passed.ends, "the last hour");
    kani::cover!(!passed.ends, "one before it");
}

/// Mana keeps an effect up for as long as there is more than it costs, whatever its hours are. Who
/// pays keeps a point.
#[kani::proof]
fn mana_keeps_it_up() {
    let cost: i32 = kani::any();
    kani::assume(cost > 0);
    let before = any_effect(Lasts::Mana {
        cost,
        form: kani::any(),
    });
    kani::assume(before.left >= 0);
    let caster = any_caster();
    let mut effect = before;
    let passed = effect.hour(caster, |_| kani::any());
    let has = caster.is_some_and(|c| c.is_near && i32::from(c.mana) > cost);
    assert!(passed.ends == !has);
    assert!(passed.paid == if has { cost } else { 0 });
    if has {
        assert!(effect == before);
        assert!(i32::from(caster.unwrap().mana) - passed.paid >= 1);
    }
    kani::cover!(has, "paid");
    kani::cover!(caster.is_some_and(|c| !c.is_near), "too far away");
    kani::cover!(caster.is_none(), "nobody pays");
}

/// It can fail: an effect that ended with its last hour, as if that had passed already, would end an
/// hour too early.
#[kani::proof]
#[kani::should_panic]
fn an_hour_too_few_is_noticed() {
    let mut effect = any_effect(Lasts::Hours);
    kani::assume(effect.left > 0);
    let before = effect.left;
    effect.hour(None, |_| false);
    kani::cover!(before == 1, "the last but one");
    assert!((effect.left <= 0) == (before == 0));
}

/// Up to the last second of 24 hours somebody keeps their effects.
#[kani::proof]
#[kani::unwind(3)]
fn a_day_ends_them_all() {
    let mut effects = Effects::default();
    effects.begin(any_effect(Lasts::Hours));
    let away: i64 = kani::any();
    effects.was_away(away);
    let count = effects.iter().count();
    assert!(count == usize::from(away < 24 * 60 * 60));
    kani::cover!(away == LONGEST_ABSENCE, "exactly 24 hours");
    kani::cover!(count == 1, "less");
}

/// Every step of strength has one back, from 1 to 18, through the ten steps of 18, and up to 100.
#[kani::proof]
#[kani::unwind(2)]
fn a_step_of_strength_has_one_back() {
    let tens: i16 = kani::any();
    let own = Strength {
        points: kani::any(),
        percent: tens,
    };
    kani::assume(own.points >= 1 && own.points < 100);
    let is_full = own.points > 18 && own.percent == 100;
    let has_steps = own.points == 18 && own.percent >= 0 && own.percent <= 100;
    kani::assume(own.points < 18 && own.percent == 0 || is_full || has_steps && tens % 10 == 0);
    assert!(own.by(1).by(-1) == own);
    if own.points > 1 {
        assert!(own.by(-1).by(1) == own);
    }
    kani::cover!(own.points == 17, "into 18");
    kani::cover!(own.points == 18 && own.percent == 50, "within 18");
    kani::cover!(own.points == 18 && own.percent == 100, "out of 18");
}
