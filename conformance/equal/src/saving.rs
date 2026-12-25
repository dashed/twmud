//! Whether somebody escapes a spell: `ImpSaveSpell` in spell_parser.c with its table `saving_throws`, and
//! `Saver::saves` in Rust, which has a rule instead of the table.

use game::class::{Class, Levels};
use game::spells::saving::{Saver, Saving};

use crate::chance::Chance;

type Draws = Chance<1>;

unsafe extern "C" {
    fn cpp_is_saved(
        levels: &[u8; 11],
        throws: &[i16; 5],
        is_god: bool,
        from: i32,
        bonus: i32,
        chance: &mut Draws,
    ) -> i32;
}

fn as_many_are_saved(rule: impl Fn(Saver, Saving, i32, &mut Draws) -> bool) {
    let (levels, throws, is_god) = (Levels(kani::any()), kani::any(), kani::any());
    let from: Saving = kani::any();
    // What the server subtracts must fit into its `int`.
    let bonus = kani::any::<i16>().into();
    let mut chance = Draws::up_to(20);
    let mut same_chance = chance;
    let there = unsafe {
        let from = from as i32;
        cpp_is_saved(&levels.0, &throws, is_god, from, bonus, &mut same_chance)
    } != 0;
    let saver = Saver {
        levels,
        throws,
        is_immortal: is_god,
    };
    let here = rule(saver, from, bonus, &mut chance);
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(there && chance.so_many() == 0, "a god");
    kani::cover!(there && chance.so_many() == 1, "luck");
    kani::cover!(!there, "none");
}

/// For somebody with any level in each class, and whatever is on them.
#[kani::proof]
#[kani::unwind(13)]
fn everybody_escapes_as_often() {
    as_many_are_saved(|saver, from, bonus, chance| saver.saves(from, bonus, chance));
}

/// The table has a number too few for them, so that they escape a wand best at level 125.
#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn a_number_that_is_not_missing_here_is_noticed() {
    as_many_are_saved(|mut saver, from, bonus, chance| {
        let psionicist = &mut saver.levels.0[Class::Psionicist as usize];
        *psionicist = 124.min(*psionicist);
        saver.saves(from, bonus, chance)
    });
}
