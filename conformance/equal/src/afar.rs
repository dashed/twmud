//! Whether something hits that somebody has thrown or fired into another room: the beginning of `range_hit`
//! in fight.c, with `CalcThaco`, the tables behind it and `BestFightingClass`, and `game::fight::finds`.
//!
//! What a race makes of somebody's abilities is for `effects::abilities`, and what comes of a hit for
//! `blows::afar`.

use game::class::Levels;
use game::fight::{Mark, Marksman, finds};
use game::world::flags::AffectFlags;
use rules::abilities::{CutAbilities, Limit};
use rules::effects::numbers::{Numbers, Strength};
use rules::flags::Immunities;
use rules::position::Position;

use crate::chance::Chance;

/// `struct shot` in afar.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Shot {
    rooms: i32,
    hit_bonus: i16,
    percent: i16,
    levels: [u8; 11],
    strength: i8,
    is_monster: bool,
    dexterity: i8,
    position: i8,
    armor: i16,
    by_immune: u32,
    target_immune: u32,
    affected: u64,
}

type Draws = Chance<1>;

unsafe extern "C" {
    fn cpp_finds(shot: &Shot, chance: &mut Draws) -> bool;
}

fn abilities(numbers: Numbers) -> CutAbilities {
    CutAbilities::of(&numbers, Limit::GodOrMonster)
}

fn it_finds_the_same(finds: impl Fn(&mut Draws, &Marksman, &Mark, i32) -> bool) {
    let shot: Shot = kani::any();
    // Nobody can see so far.
    kani::assume(0 <= shot.rooms && shot.rooms <= 1_000);
    let mut chance = Draws::up_to(20);
    let mut same_chance = chance;
    let there = unsafe { cpp_finds(&shot, &mut same_chance) };

    let by_immune = Immunities(shot.by_immune).has(Immunities::PIERCE);
    let target_immune = Immunities(shot.target_immune).has(Immunities::PIERCE);
    let by = Marksman {
        levels: (!shot.is_monster).then_some(Levels(shot.levels)),
        abilities: abilities(Numbers {
            strength: Strength {
                points: shot.strength,
                percent: shot.percent,
            },
            ..Numbers::default()
        }),
        hit_bonus: shot.hit_bonus,
        is_immune: by_immune,
    };
    let affected = AffectFlags(shot.affected);
    let mark = Mark {
        abilities: abilities(Numbers {
            dexterity: shot.dexterity,
            ..Numbers::default()
        }),
        armor: shot.armor,
        is_awake: shot.position > Position::Sleeping as i8 && !affected.has(AffectFlags::PARALYSIS),
        is_down: shot.position <= Position::Sitting as i8,
    };
    kani::cover!(there && shot.is_monster, "a monster hits");
    kani::cover!(there && mark.is_down && mark.is_awake, "somebody who sits");
    kani::cover!(
        there && !by_immune && target_immune,
        "only the target is immune"
    );
    kani::cover!(
        !there && by_immune && !target_immune,
        "only the marksman is immune"
    );
    kani::cover!(
        there && !shot.is_monster && shot.levels == [0; 11],
        "somebody without a class"
    );
    kani::cover!(there && shot.rooms > 10, "from afar");
    kani::cover!(there && shot.rooms == 1_000, "at the very end");
    assert!(finds(&mut chance, &by, &mark, shot.rooms) == there);
    assert!(chance == same_chance);
}

#[kani::proof]
#[kani::unwind(13)]
fn a_missile_finds_the_same() {
    it_finds_the_same(finds);
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn a_shorter_way_here_is_noticed() {
    it_finds_the_same(|random, by, mark, rooms| finds(random, by, mark, rooms.min(999)));
}
