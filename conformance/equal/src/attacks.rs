//! How many blows somebody has in a turn: `get_attack_count` in fight.c.

use game::fight::attacks::{Attacks, Fighter, Limbs};
use game::world::flags::MonsterFlags;
use rules::flags::MoreAffectFlags;

use crate::chance::Chance;

/// `struct fighter` in attacks.c.
#[repr(C)]
#[derive(Clone, Copy)]
struct Asked {
    flags: u64,
    more_flags: u64,
    own: i16,
    bonus: i16,
    has_limbs: bool,
    shifter: u8,
    /// How well they have learned this and the eleven others, as it counts: the C++ side writes it.
    limb: u8,
    melee: [u8; 11],
}

/// One for each of the eleven, and three for the limbs.
type Draws = Chance<14>;

unsafe extern "C" {
    fn cpp_attacks(who: &mut Asked, chance: &mut Draws) -> i32;
}

/// The server reckons with a `short`, which goes round at its ends. No monster of the world has more
/// than some.
const FURTHEST: i16 = 10_000;

fn is_the_same(rule: impl Fn(&Attacks, &mut Draws) -> i32) {
    let mut asked = Asked {
        flags: kani::any(),
        more_flags: kani::any(),
        own: kani::any(),
        bonus: kani::any(),
        has_limbs: kani::any(),
        shifter: kani::any(),
        limb: 0,
        melee: [0; 11],
    };
    kani::assume(-FURTHEST <= asked.own && asked.own <= FURTHEST);
    kani::assume(-FURTHEST <= asked.bonus && asked.bonus <= FURTHEST);
    let flags = MonsterFlags(asked.flags);
    let (is_monster, is_played) = (
        flags.has(MonsterFlags::ISNPC),
        flags.has(MonsterFlags::POLYSELF),
    );
    // Whoever is in a shape has both, and nobody has the second one alone.
    kani::assume(is_monster || !is_played);
    let bonus = asked.bonus;
    let mut chance = Draws::up_to(101);
    let mut same_chance = chance;

    let there = unsafe { cpp_attacks(&mut asked, &mut same_chance) };
    let more = MoreAffectFlags(asked.more_flags);
    let who = Attacks {
        fighter: match (is_monster, is_played) {
            (true, false) => Fighter::Monster(asked.own),
            (true, true) => Fighter::Shape(asked.own),
            (false, _) => Fighter::Player(asked.melee),
        },
        bonus,
        is_hasty: more.has(MoreAffectFlags::HASTE),
        is_slow: more.has(MoreAffectFlags::SLOW),
        limbs: asked.has_limbs.then_some(Limbs {
            learned: asked.limb,
            level: asked.shifter,
        }),
    };
    assert!(rule(&who, &mut chance) == there);
    assert!(chance == same_chance);
    // It counts in one turn, and World::takes_blows takes it as well.
    assert!(asked.bonus == 0);
    kani::cover!(
        chance.so_many() == 14 && there == 17,
        "all of them, in haste"
    );
    kani::cover!(chance.so_many() == 3 && is_monster, "the limbs of a shape");
    kani::cover!(there < 0, "less than none");
}

#[kani::proof]
#[kani::unwind(16)]
fn everybody_has_as_many_blows() {
    is_the_same(Attacks::drawn);
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::should_panic]
fn one_wrong_level_here_is_noticed() {
    is_the_same(|who, chance| {
        let limbs = who.limbs.filter(|limbs| limbs.level != 49);
        Attacks { limbs, ..*who }.drawn(chance)
    });
}
