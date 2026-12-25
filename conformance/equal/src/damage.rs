//! What is left of damage: `DamApplyProt`, `PreProcDam` and `WeaponCheck` in fight.c.
//!
//! The server doubles a damage with an `int`. Where that does not fit, C++ says nothing and the rule
//! stays at the end, so the proofs have as much as can be doubled twice. No blow comes near that.

use rules::blows::{Harm, Skin, Wards, With, arrives, resisted};
use rules::flags::{Immunities, Immunity};

#[repr(C)]
#[derive(Clone, Copy)]
struct There {
    resistant: u32,
    immune: u32,
    susceptible: u32,
}

/// The room in which somebody is, if any.
#[repr(C)]
#[derive(Clone, Copy)]
struct Place {
    is_there: bool,
    sector: i8,
}

unsafe extern "C" {
    fn cpp_shield(sanctuary: bool, tolerance: bool, to: &There, damage: i32, kind: i32) -> i32;
    fn cpp_arrives(to: &There, place: &Place, number: i32, damage: i32) -> i32;
    fn cpp_skin(
        immune: u32,
        number: i32,
        is_monster: bool,
        level: u8,
        has_weapon: bool,
        on: &[i16; 5],
        by: &[i32; 5],
        damage: i32,
    ) -> i32;
}

const MOST: i32 = i32::MAX / 4;

/// `SECT_UNDERWATER`
const UNDER_WATER: i8 = 9;

fn any_damage() -> i32 {
    let damage = kani::any();
    kani::assume(-MOST <= damage && damage <= MOST);
    damage
}

fn any_immunity() -> (There, Immunity) {
    let there = There {
        resistant: kani::any(),
        immune: kani::any(),
        susceptible: kani::any(),
    };
    let here = Immunity {
        resistant: Immunities(there.resistant),
        immune: Immunities(there.immune),
        susceptible: Immunities(there.susceptible),
    };
    (there, here)
}

/// What a shield of fire and the like does, to whoever has wards.
fn shields_are_the_same(soften: impl Fn(Wards, i32) -> i32) {
    let wards = Wards {
        sanctuary: kani::any(),
        tolerance: kani::any(),
    };
    let (there, to) = any_immunity();
    let damage = any_damage();
    // One kind of damage is one bit.
    let bit: u32 = kani::any();
    kani::assume(bit < 31);
    let kind = 1 << bit;
    let theirs = unsafe { cpp_shield(wards.sanctuary, wards.tolerance, &there, damage, kind) };
    let ours = resisted(soften(wards, damage), Immunities(kind as u32), &to);
    assert!(ours == theirs);
    kani::cover!(damage == 0 && ours == 1, "a ward leaves 1 of nothing");
    kani::cover!(ours == 7 && damage == 560, "both wards and the immune");
    kani::cover!(ours == 2 * damage && damage > 100, "double");
}

#[kani::proof]
fn a_shield_hurts_the_same() {
    shields_are_the_same(Wards::soften_shield);
}

#[kani::proof]
#[kani::should_panic]
fn a_ward_too_weak_here_is_noticed() {
    shields_are_the_same(|wards, damage| match damage {
        1_003 => damage,
        _ => wards.soften_shield(damage),
    });
}

/// What each spell, skill and weapon does to whoever is safe from some kinds, in the water or not.
#[kani::proof]
fn a_harm_arrives_the_same() {
    let (there, to) = any_immunity();
    let place = Place {
        is_there: kani::any(),
        sector: kani::any(),
    };
    let under_water = place.is_there && place.sector == UNDER_WATER;
    let (number, damage) = (kani::any(), any_damage());
    let theirs = unsafe { cpp_arrives(&there, &place, number, damage) };
    let harm = Harm::of(number);
    let ours = arrives(damage, harm, under_water, &to);
    assert!(ours == theirs);
    kani::cover!(
        ours == 4 * damage && damage > 100,
        "double, and double in the water"
    );
    kani::cover!(harm.is_none() && under_water, "of no kind");
    kani::cover!(
        place.is_there && !under_water && ours == 2 * damage && damage > 100,
        "double on land"
    );
    kani::cover!(!place.is_there && ours == 1 && damage == 20, "nowhere");
    kani::cover!(ours == 1 && damage == 20 && !under_water, "a twentieth");
}

/// Of the numbers of what is done, those of blows: `TYPE_HIT`, which is the bare hand, to
/// `TYPE_RANGEWEAPON`.
const HIT: i32 = 497;
const SHOT: i32 = 510;

/// What gets through the skin of a monster.
#[kani::proof]
#[kani::unwind(6)]
fn a_skin_lets_the_same_through() {
    let (immune, number, damage) = (kani::any(), kani::any(), any_damage());
    let (is_monster, level, has_weapon) = (kani::any(), kani::any(), kani::any());
    let (on, by): ([i16; 5], [i32; 5]) = (kani::any(), kani::any());
    let theirs = unsafe {
        cpp_skin(
            immune, number, is_monster, level, has_weapon, &on, &by, damage,
        )
    };

    let mut hit_bonus = 0_i32;
    for (on, by) in on.into_iter().zip(by) {
        // `APPLY_HITROLL` and `APPLY_HITNDAM`
        if on == 18 || on == 40 {
            hit_bonus = hit_bonus.wrapping_add(by);
        }
    }
    let with = match number {
        ..HIT | 511.. => With::Magic,
        _ if is_monster => With::Nature { level },
        HIT => With::Hands,
        _ if has_weapon => With::Weapon { hit_bonus },
        _ => With::Hands,
    };
    let skin = Skin::of(Immunities(immune));
    let ours = skin.map_or(damage, |skin| skin.let_through(damage, with));
    assert!(ours == theirs);
    let is_weapon = matches!(with, With::Weapon { .. });
    kani::cover!(
        is_weapon && skin.is_some() && ours == damage && damage > 0,
        "good enough"
    );
    kani::cover!(is_weapon && ours == 1 && damage == 20, "not good enough");
    kani::cover!(is_monster && ours == 0 && damage > 0, "a small monster");
    kani::cover!(number == SHOT && ours == 1 && damage == 20, "shot");
}
