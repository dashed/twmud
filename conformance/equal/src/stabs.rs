//! What comes of a stab from behind: `do_backstab` in skills.c, from where both stand ready to where
//! whoever was stabbed perhaps turns around, and `Stab` and `infuriates` in `game::fight`.
//!
//! Whether somebody escapes a skill, by so many levels more, is an input here:
//! `feats::as_many_are_safe_as_in_the_server` compares it. That the skills ask for this, and what is
//! read, is for `feats::skills_do_what_they_do_in_the_server`.

use game::fight::{Blow, Stab, infuriates};
use game::skills::Skill;
use game::world::flags::AffectFlags;
use rules::position::Position;

use crate::chance::Chance;

/// `struct stab` in stabs.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Asked {
    circles: bool,
    is_busy: bool,
    sees_them: bool,
    is_held: bool,
    escapes: [bool; 2],
    attackers: i8,
    position: i8,
    affected: u64,
    /// The C++ side writes it.
    how_well: u8,
}

/// `struct comes` in stabs.c.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Came {
    so_many: i32,
    skills: [i32; 2],
    more: [i32; 2],
    against: [i32; 2],
    blows: i32,
    with: i32,
    tires: i32,
    turns: bool,
}

/// Number by number, as in `chance.rs`.
impl PartialEq for Came {
    fn eq(&self, other: &Came) -> bool {
        let asked = |of: &Came, at: usize| (of.skills[at], of.more[at], of.against[at]);
        let comes = |of: &Came| (of.so_many, of.blows, of.with, of.tires, of.turns);
        comes(self) == comes(other) && (0..2).all(|at| asked(self, at) == asked(other, at))
    }
}

type Draws = Chance<1>;

unsafe extern "C" {
    fn cpp_stabs(asked: &mut Asked, came: &mut Came, chance: &mut Draws);
}

fn comes_to_the_same(
    comes_to: impl Fn(&Stab, i32, &mut dyn FnMut(Skill, i32) -> bool) -> Option<(Blow, i32)>,
    turns: impl Fn(i32, &mut Draws) -> bool,
) {
    let mut asked: Asked = kani::any();
    let mut chance = Draws::up_to(99);
    let mut same_chance = chance;
    let mut there = Came::default();
    unsafe { cpp_stabs(&mut asked, &mut there, &mut same_chance) };

    let affected = AffectFlags(asked.affected);
    let stab = Stab {
        circles: asked.circles,
        has_learned: asked.how_well > 0,
        is_awake: asked.position > Position::Sleeping as i8
            && !affected.has(AffectFlags::PARALYSIS),
        is_busy: asked.is_busy,
        sees_them: asked.sees_them,
    };
    let mut here = Came::default();
    let attackers = asked.attackers.into();
    let comes = comes_to(&stab, attackers, &mut |skill, more| {
        let at = here.so_many as usize;
        here.so_many += 1;
        here.skills[at] = skill.number().into();
        here.more[at] = more;
        asked.escapes[at]
    });
    if let Some((blow, tires)) = comes {
        here.blows = 1;
        here.with = if blow == Blow::Backstab { 48 } else { -1 };
        here.tires = tires;
    }
    here.turns = !asked.is_held && turns(attackers, &mut chance);
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(comes.is_none(), "they have seen it coming");
    kani::cover!(here.with == 48 && here.so_many == 2, "around them, and in");
    kani::cover!(
        here.with == -1 && here.so_many == 1,
        "a blow like any other"
    );
    kani::cover!(here.turns && attackers > 1, "one of many turns around");
    kani::cover!(!here.turns && !asked.is_held, "they go on");
}

#[kani::proof]
#[kani::unwind(3)]
fn a_stab_comes_to_the_same() {
    comes_to_the_same(
        |stab, attackers, is_safe| stab.comes_to(attackers, is_safe),
        |attackers, chance| infuriates(attackers, chance),
    );
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::should_panic]
fn a_crowd_that_does_not_help_here_is_noticed() {
    comes_to_the_same(
        |stab, _, is_safe| stab.comes_to(0, is_safe),
        |attackers, chance| infuriates(attackers, chance),
    );
}
