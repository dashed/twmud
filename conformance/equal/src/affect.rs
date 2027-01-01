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

fn check_any_of_len<const N: usize>(rule: &impl Fn(&Effects<u8>, i16) -> bool, skill: i16) -> bool {
    let mut items = [ZERO_RAW; 2];
    let mut effects = Effects::new();
    let mut i = N;
    while i > 0 {
        i -= 1;
        items[i].of = kani::any();
        effects.begin(to_effect(items[i]));
    }
    let theirs = unsafe { cpp_affected_by_spell(items.as_ptr(), N as i32, skill) };
    let ours = rule(&effects, skill);
    if N == 2 {
        kani::cover!(
            theirs && items[1].of == skill && items[0].of != skill,
            "found at tail"
        );
        kani::cover!(!theirs, "not found");
    }
    assert!(ours == theirs);
    ours
}

fn check_any_of(rule: impl Fn(&Effects<u8>, i16) -> bool) {
    let skill: i16 = kani::any();
    if kani::any() {
        let ours = check_any_of_len::<0>(&rule, skill);
        kani::cover!(!ours, "no effects");
    } else if kani::any() {
        let _ = check_any_of_len::<1>(&rule, skill);
    } else {
        let _ = check_any_of_len::<2>(&rule, skill);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn any_of_finds_the_same() {
    check_any_of(Effects::any_of);
}

#[kani::proof]
#[kani::unwind(5)]
#[kani::should_panic]
fn wrong_spell_here_is_noticed() {
    check_any_of(|effects, skill| effects.any_of(skill.wrapping_add(1)));
}

fn check_join_len<const N: usize>(rule: &impl Fn(&mut Effects<u8>, Effect<u8>, Joining)) {
    let mut items = [ZERO_RAW; 2];
    let mut effects = Effects::new();
    let mut i = N;
    while i > 0 {
        i -= 1;
        items[i] = any_raw_effect();
        effects.begin(to_effect(items[i]));
    }
    let mut added = any_raw_effect();
    added.flags = kani::any();
    let joining = Joining {
        half_the_time: kani::any(),
        half_the_strength: kani::any(),
    };

    let incoming = to_effect(added);
    // Also verify `Effect::joined` directly whenever the first matching entry exists.
    let first_match = if N >= 1 && items[0].of == added.of && items[0].on == added.on {
        Some(items[0])
    } else if N >= 2 && items[1].of == added.of && items[1].on == added.on {
        Some(items[1])
    } else {
        None
    };

    if N == 2 {
        kani::cover!(first_match.is_none(), "no match prepends");
        kani::cover!(
            first_match.is_some() && joining.half_the_time && joining.half_the_strength,
            "joined and averaged both"
        );
        kani::cover!(
            first_match.is_some() && !joining.half_the_time && !joining.half_the_strength,
            "joined without averaging"
        );
    }

    rule(&mut effects, incoming, joining);

    let mut out = [ZERO_RAW; 4];
    let out_len = unsafe {
        cpp_affect_join(
            items.as_ptr(),
            N as i32,
            &added,
            joining.half_the_time,
            joining.half_the_strength,
            out.as_mut_ptr(),
        )
    } as usize;

    assert!(effects.list().len() == out_len);
    let mut idx = 0;
    while idx < out_len {
        assert!(from_effect(effects.list()[idx].1) == out[idx]);
        idx += 1;
    }
    if let Some(matched) = first_match {
        let direct = incoming.joined(&to_effect(matched), joining);
        assert!(from_effect(direct) == out[0]);
    }
}

fn check_join(rule: impl Fn(&mut Effects<u8>, Effect<u8>, Joining)) {
    if kani::any() {
        check_join_len::<0>(&rule);
    } else if kani::any() {
        check_join_len::<1>(&rule);
    } else {
        check_join_len::<2>(&rule);
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn join_combines_the_same() {
    check_join(|effects, effect, joining| {
        effects.join(effect, joining);
    });
}

#[kani::proof]
#[kani::unwind(5)]
#[kani::should_panic]
fn half_time_forgotten_here_is_noticed() {
    check_join(|effects, effect, mut joining| {
        joining.half_the_time = false;
        effects.join(effect, joining);
    });
}
