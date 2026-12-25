//! How likely a blow hits: the end of `HitOrMiss` in fight.c, for whoever can defend themselves and
//! does not dodge. How likely somebody dodges is reckoned with floats, and
//! `blows::tables::everybody_dodges_as_often_as_in_the_server` compares each case of it.

use game::fight::{hits, sight_of};
use rules::blows::{Sight, Striker, Struck, chance_to_hit};

use crate::chance::Chance;

#[repr(C)]
#[derive(Clone, Copy)]
struct Side {
    hit_bonus: i16,
    armor: i16,
    dexterity: i8,
    level: u8,
}

unsafe extern "C" {
    fn cpp_hits(
        by: &Side,
        to: &Side,
        attackers: i8,
        blind: bool,
        has_skills: bool,
        learned: &mut i32,
        draws: &mut Chance<2>,
    ) -> bool;
}

fn any_side() -> Side {
    Side {
        hit_bonus: kani::any(),
        armor: kani::any(),
        dexterity: kani::any(),
        level: kani::any(),
    }
}

/// As it counts: 1 at least, and 25 at most for a monster.
fn dexterity(of: Side) -> u8 {
    of.dexterity.clamp(1, 25) as u8
}

fn hits_are_the_same(rule: impl Fn(&mut Chance<2>, Striker, Struck) -> bool) {
    let (by, to) = (any_side(), any_side());
    // It is counted in a `char`, in which no more than 127 find room.
    let attackers: i8 = kani::any();
    kani::assume(attackers >= 0);
    let (blind, has_skills) = (kani::any(), kani::any());
    let mut there = Chance::up_to(101);
    let mut here = there;
    let mut learned = 0;
    let theirs = unsafe {
        cpp_hits(
            &by,
            &to,
            attackers,
            blind,
            has_skills,
            &mut learned,
            &mut there,
        )
    };

    // A skill is from 0 to 255 in the server.
    let learned = u8::try_from(learned).unwrap();
    let striker = Striker {
        level: by.level,
        hit_bonus: by.hit_bonus,
        dexterity: dexterity(by),
        sight: sight_of(&mut here, blind, learned),
    };
    let struck = Struck {
        level: to.level,
        armor: to.armor,
        dexterity: dexterity(to),
        attackers: attackers as u32,
    };
    assert!(rule(&mut here, striker, struck) == theirs);
    assert!(there == here);
    let chance = chance_to_hit(striker, struck);
    kani::cover!(theirs && chance == 2, "with a 1 only");
    kani::cover!(theirs && chance > 100, "always");
    kani::cover!(theirs && striker.sight == Sight::Feels, "in the dark");
    kani::cover!(
        theirs && by.level > 125 && attackers > 9,
        "no mortal in a crowd"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn a_blow_hits_the_same() {
    hits_are_the_same(hits);
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::should_panic]
fn one_wrong_number_here_is_noticed() {
    hits_are_the_same(|random, by, to| {
        let armor = if to.armor == -193 { -203 } else { to.armor };
        hits(random, by, Struck { armor, ..to })
    });
}
