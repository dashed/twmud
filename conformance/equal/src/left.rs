//! What is left of a blow, a spell or a skill when it gets to somebody: `DamageTrivia` in fight.c, with
//! `PreProcDam` and `WeaponCheck`, which it calls.
//!
//! Not here:
//! - What saves a life, and who falls off a mount.
//! - The two draws, for "You're exhausted" and for "You fight HARDER": nobody counts them here.
//!   `blows::whole` compares them.
//! - Somebody who is struck in the shape of a monster. The rule is told whether they are a player.

use rules::blows::{Feels, Target, Wards, With, left_of};
use rules::flags::{Immunities, Immunity};

#[repr(C)]
#[derive(Clone, Copy)]
struct Striker {
    hit_points: i32,
    most_hit_points: i32,
    most_movement: i32,
    movement: i16,
    is_monster: bool,
    has_weapon: bool,
    level: u8,
    on: [i16; 5],
    by: [i32; 5],
}

/// The room in which somebody is, if any.
#[repr(C)]
#[derive(Clone, Copy)]
struct Place {
    is_there: bool,
    sector: i8,
}

/// `SECT_UNDERWATER`
const UNDER_WATER: i8 = 9;

#[repr(C)]
#[derive(Clone, Copy)]
struct Struck {
    resistant: u32,
    immune: u32,
    susceptible: u32,
    sanctuary: bool,
    tolerance: bool,
    is_player: bool,
    place: Place,
}

#[repr(C)]
struct Left {
    lost: i32,
    wears: i32,
}

unsafe extern "C" {
    fn cpp_left_of(damage: i32, number: i32, by: &Striker, to: &Struck, left: &mut Left);
}

/// Despair makes half as much again of it, and water and a weakness double it, which still fits into an
/// `int`. Beyond that C++ says nothing, and the rule stays at the end. No blow comes near it.
const MOST: i32 = i32::MAX / 8;

/// Of the numbers of what is done, those of blows: `TYPE_HIT`, which is the bare hand, to
/// `TYPE_RANGEWEAPON`.
const HIT: i32 = 497;
const SHOT: i32 = 510;

fn strikes_with(number: i32, by: &Striker) -> With {
    let mut hit_bonus = 0_i32;
    for (on, by) in by.on.into_iter().zip(by.by) {
        // `APPLY_HITROLL` and `APPLY_HITNDAM`
        if on == 18 || on == 40 {
            hit_bonus = hit_bonus.wrapping_add(by);
        }
    }
    if !(HIT..=SHOT).contains(&number) {
        With::Magic
    } else if by.is_monster {
        With::Nature { level: by.level }
    } else if number != HIT && by.has_weapon {
        With::Weapon { hit_bonus }
    } else {
        With::Hands
    }
}

fn as_much_is_left(rule: impl Fn(i32, Feels, i32, With, &Target) -> i32) {
    let by = Striker {
        hit_points: kani::any(),
        most_hit_points: kani::any(),
        most_movement: kani::any(),
        movement: kani::any(),
        is_monster: kani::any(),
        has_weapon: kani::any(),
        level: kani::any(),
        on: kani::any(),
        by: kani::any(),
    };
    // Fifteen times as many fit into an `int`.
    kani::assume(by.most_hit_points.unsigned_abs() <= i32::MAX as u32 / 15);
    kani::assume(by.most_movement.unsigned_abs() <= i32::MAX as u32 / 15);
    let there = Struck {
        resistant: kani::any(),
        immune: kani::any(),
        susceptible: kani::any(),
        sanctuary: kani::any(),
        tolerance: kani::any(),
        is_player: kani::any(),
        place: Place {
            is_there: kani::any(),
            sector: kani::any(),
        },
    };
    let to = Target {
        wards: Wards {
            sanctuary: there.sanctuary,
            tolerance: there.tolerance,
        },
        is_player: there.is_player,
        under_water: there.place.is_there && there.place.sector == UNDER_WATER,
        immunity: Immunity {
            resistant: Immunities(there.resistant),
            immune: Immunities(there.immune),
            susceptible: Immunities(there.susceptible),
        },
    };
    let (damage, number) = (kani::any(), kani::any());
    kani::assume(-MOST <= damage && damage <= MOST);

    let mut theirs = Left { lost: 0, wears: 0 };
    unsafe { cpp_left_of(damage, number, &by, &there, &mut theirs) };
    let feels = Feels::of(
        by.movement,
        by.most_movement,
        by.hit_points,
        by.most_hit_points,
    );
    let with = strikes_with(number, &by);
    let ours = rule(damage, feels, number, with, &to);
    assert!(ours == theirs.wears);
    assert!(ours.max(0) == theirs.lost);

    let is_weapon = matches!(with, With::Weapon { .. });
    kani::cover!(
        feels.exhausted && feels.desperate && ours > 0,
        "exhausted and desperate"
    );
    kani::cover!(
        there.sanctuary && there.tolerance && there.is_player && ours == 4,
        "both wards"
    );
    kani::cover!(is_weapon && ours == 1 && damage == 20, "not good enough");
    kani::cover!(
        ours == 4 * damage && damage > 100,
        "double, and double in the water"
    );
    kani::cover!(
        there.place.is_there && !to.under_water && ours == 2 * damage && damage > 100,
        "double on land"
    );
}

#[kani::proof]
#[kani::unwind(6)]
fn as_much_is_left_of_everything() {
    as_much_is_left(left_of);
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::should_panic]
fn one_wrong_number_here_is_noticed() {
    as_much_is_left(|damage, by, number, with, to| {
        left_of(damage + i32::from(damage == 1_003), by, number, with, to)
    });
}
