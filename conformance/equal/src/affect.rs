//! Spell presence and effect joining: `affected_by_spell` and `affect_join` in handler.c.

use rules::effects::Effects;
use rules::effects::change::Change;
use rules::effects::lasting::{Effect, Joining, Lasts};

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct RawEffect {
    of: i16,
    left: i16,
    on: i8,
    by: i64,
    flags: i64,
}

unsafe extern "C" {
    fn cpp_affected_by_spell(items: *const RawEffect, len: i32, skill: i16) -> bool;
    fn cpp_affect_join(
        items: *const RawEffect,
        len: i32,
        added: &RawEffect,
        avg_dur: bool,
        avg_mod: bool,
        out: *mut RawEffect,
    ) -> i32;
}

const MAX_MOD: i64 = 1 << 60;

fn to_effect(raw: RawEffect) -> Effect<u8> {
    Effect {
        of: raw.of,
        left: raw.left,
        change: Change {
            on: raw.on,
            by: raw.by,
            flags: raw.flags,
        },
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    }
}

fn from_effect(effect: Effect<u8>) -> RawEffect {
    RawEffect {
        of: effect.of,
        left: effect.left,
        on: effect.change.on,
        by: effect.change.by,
        flags: effect.change.flags,
    }
}

fn any_raw_effect() -> RawEffect {
    let by: i64 = kani::any();
    kani::assume(-MAX_MOD <= by && by <= MAX_MOD);
    RawEffect {
        of: kani::any(),
        left: kani::any(),
        on: kani::any(),
        by,
        flags: 0,
    }
}

const ZERO_RAW: RawEffect = RawEffect {
    of: 0,
    left: 0,
    on: 0,
    by: 0,
    flags: 0,
};

fn check_any_of(rule: impl Fn(&Effects<u8>, i16) -> bool) {
    let skill: i16 = kani::any();
    if kani::any() {
        let items = [ZERO_RAW; 2];
        let effects: Effects<u8> = Effects::new();
        let theirs = unsafe { cpp_affected_by_spell(items.as_ptr(), 0, skill) };
        let ours = rule(&effects, skill);
        kani::cover!(!theirs, "no effects");
        assert!(ours == theirs);
    } else if kani::any() {
        let first = RawEffect {
            of: kani::any(),
            ..ZERO_RAW
        };
        let items = [first, ZERO_RAW];
        let (effects, _) = Effects::for_menu_proof(to_effect(first), None);
        let theirs = unsafe { cpp_affected_by_spell(items.as_ptr(), 1, skill) };
        let ours = rule(&effects, skill);
        assert!(ours == theirs);
    } else {
        let first = RawEffect {
            of: kani::any(),
            ..ZERO_RAW
        };
        let second = RawEffect {
            of: kani::any(),
            ..ZERO_RAW
        };
        let items = [first, second];
        let (effects, _) = Effects::for_menu_proof(to_effect(first), Some(to_effect(second)));
        let theirs = unsafe { cpp_affected_by_spell(items.as_ptr(), 2, skill) };
        let ours = rule(&effects, skill);
        kani::cover!(
            theirs && second.of == skill && first.of != skill,
            "found at tail"
        );
        kani::cover!(!theirs, "not found");
        assert!(ours == theirs);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn any_of_finds_the_same() {
    check_any_of(Effects::any_of);
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::should_panic]
fn wrong_spell_here_is_noticed() {
    check_any_of(|effects, skill| effects.any_of(skill.wrapping_add(1)));
}

fn check_join(rule: impl Fn(Effect<u8>, &Effect<u8>, Joining) -> Effect<u8>) {
    let existing = any_raw_effect();
    let mut added = any_raw_effect();
    added.of = existing.of;
    added.on = existing.on;
    added.flags = kani::any();
    let joining = Joining {
        half_the_time: kani::any(),
        half_the_strength: kani::any(),
    };
    let has_other: bool = kani::any();
    let (items, len) = if has_other {
        let other = any_raw_effect();
        kani::assume(other.of != added.of || other.on != added.on);
        ([other, existing], 2i32)
    } else {
        ([existing, ZERO_RAW], 1i32)
    };

    kani::cover!(
        !has_other && joining.half_the_time && joining.half_the_strength,
        "joined head and averaged both"
    );
    kani::cover!(
        has_other && !joining.half_the_time && !joining.half_the_strength,
        "joined after non-matching head without averaging"
    );

    let ours = rule(to_effect(added), &to_effect(existing), joining);
    let mut out = [ZERO_RAW; 3];
    let out_len = unsafe {
        cpp_affect_join(
            items.as_ptr(),
            len,
            &added,
            joining.half_the_time,
            joining.half_the_strength,
            out.as_mut_ptr(),
        )
    };

    assert!(out_len == len);
    assert!(from_effect(ours) == out[0]);
    if has_other {
        assert!(out[1] == items[0]);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn join_combines_the_same() {
    check_join(Effect::joined);
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::should_panic]
fn half_time_forgotten_here_is_noticed() {
    check_join(|incoming, existing, mut joining| {
        joining.half_the_time = false;
        incoming.joined(existing, joining)
    });
}
