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

fn build_effects(items: &[RawEffect; 2], len: usize) -> Effects<u8> {
    let mut effects = Effects::new();
    // Begin oldest first so `effects.list()` has `items[0]` at the head, matching `ch->affected`.
    match len {
        0 => {}
        1 => {
            effects.begin(to_effect(items[0]));
        }
        _ => {
            effects.begin(to_effect(items[1]));
            effects.begin(to_effect(items[0]));
        }
    }
    effects
}

fn check_any_of(rule: impl Fn(&Effects<u8>, i16) -> bool) {
    let items = [
        RawEffect {
            of: kani::any(),
            left: 0,
            on: 0,
            by: 0,
            flags: 0,
        },
        RawEffect {
            of: kani::any(),
            left: 0,
            on: 0,
            by: 0,
            flags: 0,
        },
    ];
    let len: usize = kani::any_where(|n| *n <= 2);
    let skill: i16 = kani::any();
    let effects = build_effects(&items, len);
    let theirs = unsafe { cpp_affected_by_spell(items.as_ptr(), len as i32, skill) };
    let ours = rule(&effects, skill);
    assert!(ours == theirs);
    kani::cover!(len == 0 && !ours, "no effects");
    kani::cover!(
        len == 2 && ours && items[1].of == skill && items[0].of != skill,
        "found at tail"
    );
    kani::cover!(len == 2 && !ours, "not found");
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

fn check_join(rule: impl Fn(&mut Effects<u8>, Effect<u8>, Joining)) {
    let items = [any_raw_effect(), any_raw_effect()];
    let len: usize = kani::any_where(|n| *n <= 2);
    let mut added = any_raw_effect();
    added.flags = kani::any();
    let joining = Joining {
        half_the_time: kani::any(),
        half_the_strength: kani::any(),
    };

    let mut effects = build_effects(&items, len);
    let incoming = to_effect(added);
    // Also verify `Effect::joined` directly whenever the first matching entry exists.
    let first_match = if len >= 1 && items[0].of == added.of && items[0].on == added.on {
        Some(items[0])
    } else if len >= 2 && items[1].of == added.of && items[1].on == added.on {
        Some(items[1])
    } else {
        None
    };

    rule(&mut effects, incoming, joining);

    let mut out = [RawEffect {
        of: 0,
        left: 0,
        on: 0,
        by: 0,
        flags: 0,
    }; 4];
    let out_len = unsafe {
        cpp_affect_join(
            items.as_ptr(),
            len as i32,
            &added,
            joining.half_the_time,
            joining.half_the_strength,
            out.as_mut_ptr(),
        )
    } as usize;

    assert!(effects.list().len() == out_len);
    for (i, (_, effect)) in effects.list().iter().enumerate() {
        assert!(from_effect(*effect) == out[i]);
    }
    if let Some(matched) = first_match {
        let direct = incoming.joined(&to_effect(matched), joining);
        assert!(from_effect(direct) == out[0]);
    }

    kani::cover!(first_match.is_none() && len == 2, "no match prepends");
    kani::cover!(
        first_match.is_some() && joining.half_the_time && joining.half_the_strength,
        "joined and averaged both"
    );
    kani::cover!(
        first_match.is_some() && !joining.half_the_time && !joining.half_the_strength && len == 2,
        "joined without averaging"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn join_combines_the_same() {
    check_join(|effects, effect, joining| {
        effects.join(effect, joining);
    });
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::should_panic]
fn half_time_forgotten_here_is_noticed() {
    check_join(|effects, effect, mut joining| {
        joining.half_the_time = false;
        effects.join(effect, joining);
    });
}
