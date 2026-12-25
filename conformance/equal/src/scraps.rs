//! What breaks when somebody is hurt: `DamageStuff` and `ItemSave` in scrap.c, with the table
//! `ItemSaveThrows` in constants.c, and `suffers` and `withstands` in `game::scraps`.
//!
//! One try is proved. Armor and weapons are tried up to 76 times (`DamagedByAttack` and `harms`): that is
//! compared in the suite (`scraps::`), as no proof of so many has ended yet.
//!
//! Here they are in no arena and the gods have not set that everybody may kill everybody, and nobody
//! has anything but what they wear: elsewhere nothing breaks, whatever the numbers say. That, what
//! becomes of the things, and that all of them are asked in the same order, is compared. In the
//! server the auras of fire and of acid harm things too, and Rust has no such skills yet.

use game::fight::{Breath, Means, Strike};
use game::scraps::{Harm, Suffers, suffers, withstands};
use game::skills::Skill;
use game::world::code::Coded;
use game::world::flags::ItemFlags;
use game::world::live::Slot;
use game::world::template::Effect;

use crate::chance::Chance;

/// `struct suffers` in scraps.c.
#[repr(C)]
#[derive(PartialEq, Eq)]
struct There {
    by: i32,
    /// A bit for each place.
    at: i32,
}

type Draws = Chance<2>;

unsafe extern "C" {
    fn cpp_suffers(with: i32, damage: i32, chance: &mut Draws) -> There;
    fn cpp_withstands(
        kind: i32,
        flags: u64,
        on: &[i16; 5],
        by: &[i64; 5],
        harm: i32,
        chance: &mut Draws,
    ) -> i32;
}

/// `FIRE_DAMAGE` and the others.
fn number(by: Harm) -> i32 {
    match by {
        Harm::Fire => 1,
        Harm::Lightning => 3,
        Harm::Blow => 4,
        Harm::Acid => 5,
    }
}

/// Whatever somebody can be hurt with, by its number.
fn anything() -> Means {
    const BREATHS: [Breath; 5] = [
        Breath::Fire,
        Breath::PoisonGas,
        Breath::Frost,
        Breath::Acid,
        Breath::Lightning,
    ];
    let number: usize = kani::any();
    let skill = Skill::from_number(number as i32);
    let known = match number {
        ..490 => skill.map(Means::Skill),
        491..=495 => Some(Means::Breath(BREATHS[number - 491])),
        497..=510 => Some(Means::Strike(Strike::ALL[number - 497])),
        511 => Some(Means::Suffering),
        512 => Some(Means::Struggle),
        _ => None,
    };
    kani::assume(known.is_some());
    known.unwrap()
}

fn as_much_suffers(rule: impl Fn(Means, i32, &mut Draws) -> Option<Suffers>) {
    // The second one is for a place, from the neck to what the hands hold.
    let mut chance = Draws::up_to(100);
    kani::assume((3..=17).contains(&chance.drawn(1)));
    let mut same_chance = chance;
    let (with, damage) = (anything(), kani::any());
    let there = unsafe { cpp_suffers(with.number(), damage, &mut same_chance) };
    let here = match rule(with, damage, &mut chance) {
        None => There { by: 0, at: 0 },
        Some(Suffers::At(slot)) => There {
            by: number(Harm::Blow),
            at: 1 << slot as i32,
        },
        Some(Suffers::All(by)) => There {
            by: number(by),
            at: (1 << Slot::ALL.len()) - 1,
        },
    };
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(there.by == 4, "a blow");
    kani::cover!(there.by == 5, "acid");
    kani::cover!(there.by == 0 && chance.so_many() == 2, "too weak a blow");
}

#[kani::proof]
#[kani::unwind(28)]
fn as_much_can_break() {
    as_much_suffers(suffers);
}

#[kani::proof]
#[kani::unwind(28)]
#[kani::should_panic]
fn one_wrong_bite_here_is_noticed() {
    as_much_suffers(|with, damage, chance| {
        let is_bite = with == Means::Strike(Strike::Bite);
        suffers(with, damage - i32::from(is_bite && damage == 16), chance)
    });
}

/// A thing of any kind, with any flags and any five effects, that is harmed by any of the four.
struct Thing {
    kind: i8,
    flags: u64,
    on: [i16; 5],
    by: [i64; 5],
    harm: Harm,
}

impl Thing {
    fn any() -> Thing {
        Thing {
            kind: kani::any(),
            flags: kani::any(),
            on: kani::any(),
            by: kani::any(),
            harm: kani::any(),
        }
    }

    fn effects(&self) -> [Effect; 5] {
        [0, 1, 2, 3, 4].map(|at| Effect {
            on: self.on[at],
            by: self.by[at],
        })
    }

    fn there(&self, chance: &mut Draws) -> bool {
        let (kind, harm) = (self.kind.into(), number(self.harm));
        unsafe { cpp_withstands(kind, self.flags, &self.on, &self.by, harm, chance) != 0 }
    }
}

fn is_as_strong(luck: i32) {
    let mut chance = Draws::up_to(20);
    let mut same_chance = chance;
    let thing = Thing::any();
    let there = thing.there(&mut same_chance);
    let (kind, flags) = (Coded::from_number(thing.kind), ItemFlags(thing.flags));
    let mut effects = thing.effects();
    if luck != 0 && effects[4].on == 24 {
        effects[4].by = effects[4].by.wrapping_add(luck.into());
    }
    let here = withstands(kind, flags, &effects, thing.harm, &mut chance);
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(there && chance.so_many() == 0, "it was hardened");
    kani::cover!(!there && chance.so_many() == 1, "it gives way");
    kani::cover!(there && thing.kind == 0, "of no kind");
}

#[kani::proof]
#[kani::unwind(28)]
fn a_thing_withstands_as_much() {
    is_as_strong(0);
}

#[kani::proof]
#[kani::unwind(28)]
#[kani::should_panic]
fn one_wrong_effect_here_is_noticed() {
    is_as_strong(1);
}
