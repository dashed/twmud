//! What a monster is worth to whoever kills it: `balance_exp` in db.mobile.c, and `Worth::experience` in Rust.

use game::world::making::Worth;

unsafe extern "C" {
    fn cpp_experience(
        attacks: i16,
        hit_points: i32,
        dice: &[i8; 2],
        armor: i16,
        abilities: &[i8; 5],
        level: u8,
    ) -> i64;
}

fn as_much_is_learned(worth: Worth, rule: impl Fn(Worth) -> i64) -> i64 {
    let Worth {
        attacks,
        hit_points,
        dice,
        sides,
        armor,
        abilities,
        level,
    } = worth;
    let there = unsafe {
        cpp_experience(
            attacks,
            hit_points,
            &[dice, sides],
            armor,
            &abilities,
            level,
        )
    };
    assert!(rule(worth) == there);
    there
}

/// What counts, and how much, for any monster of these levels. Their factor is 1. Above them it is a
/// fraction, and no solver came to an end in ten minutes for all monsters of a level.
fn of_a_beginner(rule: impl Fn(Worth) -> i64) {
    let worth: Worth = kani::any();
    kani::assume(worth.level < 10);
    let learned = as_much_is_learned(worth, rule);
    kani::cover!(learned > 0, "worth something");
    kani::cover!(learned < 0, "worth less than nothing");
}

/// The factor of each level, for monsters that have nothing but attacks. That it is the same for all others
/// is compared, with some shipped ones for each level: `world::the_shipped`.
fn of_any_level(rule: impl Fn(Worth) -> i64) {
    let attacks: i8 = kani::any();
    let level = kani::any();
    let worth = Worth {
        attacks: attacks.into(),
        hit_points: 0,
        dice: 0,
        sides: 0,
        armor: 0,
        abilities: [0; 5],
        level,
    };
    as_much_is_learned(worth, rule);
    kani::cover!(level < 10, "a beginner");
    kani::cover!(level == 60, "a fraction");
    kani::cover!(level == 255, "the highest");
}

#[kani::proof]
fn every_beginner_is_worth_the_same() {
    of_a_beginner(Worth::experience);
}

#[kani::proof]
fn every_level_has_the_same_factor() {
    of_any_level(Worth::experience);
}

#[kani::proof]
#[kani::should_panic]
fn a_die_too_few_here_is_noticed() {
    of_a_beginner(|worth| {
        let sides = if worth.sides == 7 { 6 } else { worth.sides };
        Worth { sides, ..worth }.experience()
    });
}

#[kani::proof]
#[kani::should_panic]
fn a_level_too_few_here_is_noticed() {
    of_any_level(|worth| {
        let level = if worth.level == 130 { 129 } else { worth.level };
        Worth { level, ..worth }.experience()
    });
}
