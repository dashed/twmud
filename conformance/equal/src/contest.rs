//! Somebody tries something on somebody else: `SkillChance`, `CalcStunDuration`, `SkillSave` and what helps
//! against `do_hypnosis` in skills.c, and `Contest`, `Stun`, `outdoes` and `hold_of_their_mind` in
//! `game::skills`.
//!
//! How well somebody can do such things at all is a number here. What of a character counts, and how a
//! race limits it, is for `effects::abilities` and all that compares whole fights and spells.

use game::skills::{Ability, Contender, Contest, Modifiers, Stun, hold_of_their_mind, outdoes};
use game::world::flags::Immunities;
use game::world::template::Immunity;
use rules::abilities::{CutAbilities, Limit};
use rules::effects::numbers::{Numbers, Strength};

use crate::chance::Chance;

/// `struct contender` in contest.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Somebody {
    weight: i32,
    height: i32,
    immune: u32,
    resistant: u32,
    susceptible: u32,
    armor: i16,
    strength: i8,
    dexterity: i8,
    intelligence: i8,
    wisdom: i8,
    constitution: i8,
    charisma: i8,
    level: u8,
}

type Draws = Chance<2>;

unsafe extern "C" {
    fn cpp_goes_well(
        one: &Somebody,
        other: &Somebody,
        has_other: bool,
        base: i32,
        against: u32,
        counts: i32,
        is_skill: bool,
        how_well: i8,
        chance: &mut Draws,
    ) -> i32;
    fn cpp_rounds(one: &Somebody, other: &Somebody, skill: i32) -> i32;
    fn cpp_outdoes(
        one: &Somebody,
        other: &Somebody,
        class: i32,
        level: u8,
        chance: &mut Draws,
    ) -> i32;
    /// A stretch of `do_hypnosis`.
    fn cpp_hold(one: &Somebody, other: &Somebody) -> i32;
}

impl Somebody {
    fn contender(&self) -> Contender {
        let numbers = Numbers {
            strength: Strength {
                points: self.strength,
                percent: 0,
            },
            dexterity: self.dexterity,
            intelligence: self.intelligence,
            wisdom: self.wisdom,
            constitution: self.constitution,
            charisma: self.charisma,
            ..Numbers::default()
        };
        Contender {
            level: self.level,
            abilities: CutAbilities::of(&numbers, Limit::GodOrMonster),
            armor: self.armor,
            weight: self.weight,
            height: self.height,
            immunity: self.immunity(),
        }
    }

    fn immunity(&self) -> Immunity {
        Immunity {
            immune: Immunities(self.immune),
            resistant: Immunities(self.resistant),
            susceptible: Immunities(self.susceptible),
        }
    }
}

/// In the order in which the server adds them up.
const COUNTS: [(Ability, Modifiers); 6] = [
    (Ability::Dexterity, Modifiers::DEX),
    (Ability::Intelligence, Modifiers::INT),
    (Ability::Wisdom, Modifiers::WIS),
    (Ability::Charisma, Modifiers::CHA),
    (Ability::Constitution, Modifiers::CON),
    (Ability::Strength, Modifiers::STR),
];

/// How likely it is to go well, and one draw that decides, against somebody or nobody.
fn goes_as_well(
    goes_well: impl Fn(&Contest, i32, &Contender, Option<&Contender>, &mut Draws) -> bool,
) {
    let (one, other): (Somebody, Somebody) = (kani::any(), kani::any());
    let (has_other, is_skill, how_well) = (kani::any(), kani::any(), kani::any());
    let mut chance = Draws::up_to(100);
    let mut same_chance = chance;
    // All that the game asks with are numbers of percent.
    let between_equals = kani::any::<i16>().into();
    let against = kani::any();
    // Any of the six, each once.
    let (mut modifiers, mut some, mut so_many) = (0, [Ability::Strength; COUNTS.len()], 0);
    for (ability, modifier) in COUNTS {
        if kani::any() {
            modifiers |= modifier.0;
            some[so_many] = ability;
            so_many += 1;
        }
    }
    let armor = kani::any();
    if armor {
        modifiers |= Modifiers::AC.0;
    }
    let contest = Contest {
        between_equals,
        counts: &Box::leak(Box::new(some))[..so_many],
        armor,
        against: Immunities(against),
    };
    let there = unsafe {
        cpp_goes_well(
            &one,
            &other,
            has_other,
            between_equals,
            against,
            modifiers as i32,
            is_skill,
            how_well,
            &mut same_chance,
        )
    } != 0;
    let skill = if is_skill { how_well.into() } else { 0 };
    let whom = has_other.then(|| other.contender());
    let here = goes_well(
        &contest,
        skill,
        &one.contender(),
        whom.as_ref(),
        &mut chance,
    );
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(here && other.immune & against != 0 && has_other, "immune");
    kani::cover!(here && !has_other, "against nobody");
    kani::cover!(!here && so_many == 6, "all six");
}

fn lie_as_long(rounds: impl Fn(Stun, &Contender, &Contender) -> i32) {
    let (one, other): (Somebody, Somebody) = (kani::any(), kani::any());
    let stun = match kani::any::<u8>() {
        0 => Stun::Bash,
        1 => Stun::Trip,
        2 => Stun::Pinch,
        3 => Stun::Stun,
        _ => Stun::Paralysis,
    };
    let there = unsafe { cpp_rounds(&one, &other, stun.skill().number().into()) };
    let here = rounds(stun, &one.contender(), &other.contender());
    assert!(here == there);
    kani::cover!(here == 0, "none");
    kani::cover!(here > 6, "many");
}

fn outdoes_as_often(rule: impl Fn(u8, &Contender, &Contender, &mut Draws) -> bool) {
    let (one, other): (Somebody, Somebody) = (kani::any(), kani::any());
    let class = kani::any_where(|class| (0..11).contains(class));
    let level = kani::any();
    let mut chance = Draws::up_to(101);
    let mut same_chance = chance;
    let there = unsafe { cpp_outdoes(&one, &other, class, level, &mut same_chance) } != 0;
    let here = rule(level, &one.contender(), &other.contender(), &mut chance);
    assert!(here == there);
    assert!(chance == same_chance);
    kani::cover!(here, "they do");
    kani::cover!(!here, "they do not");
}

#[kani::proof]
#[kani::unwind(8)]
fn it_goes_as_well() {
    goes_as_well(|contest, skill, one, other, chance| {
        contest.chance(skill, one, other).comes(chance)
    });
}

/// Constitution helps only the one whom it is tried on.
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_constitution_that_helps_both_here_is_noticed() {
    goes_as_well(|contest, skill, one, other, chance| {
        let is_hardy = contest.counts.contains(&Ability::Constitution);
        let own = i32::from(one.abilities.constitution()) - 13;
        let more = if is_hardy && other.is_some() { own } else { 0 };
        contest.chance(skill + more, one, other).comes(chance)
    });
}

#[kani::proof]
#[kani::unwind(8)]
fn everybody_lies_as_long() {
    lie_as_long(Stun::rounds);
}

/// Whoever is immune and resists it as well has both.
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_resistance_that_is_not_asked_for_here_is_noticed() {
    lie_as_long(|stun, one, other| {
        let mut other = *other;
        if other.immunity.immune.has(Immunities::HOLD) {
            other.immunity.resistant = Immunities(0);
        }
        stun.rounds(one, &other)
    });
}

#[kani::proof]
#[kani::unwind(8)]
fn everybody_is_outdone_as_often() {
    outdoes_as_often(|level, one, other, chance| outdoes(level, one, other, chance));
}

/// One wants to be the master of the mind of the other.
fn have_the_same_hold(rule: impl Fn(i32, i32, &Immunity) -> i32) {
    let (one, other): (Somebody, Somebody) = (kani::any(), kani::any());
    let there = unsafe { cpp_hold(&one, &other) };
    let above = i32::from(other.level) - i32::from(one.level);
    let more_wits = i32::from(other.intelligence) - i32::from(one.intelligence);
    assert!(rule(above, more_wits, &other.immunity()) == there);
    kani::cover!(above < 0 && above % 5 != 0, "it is not even");
    kani::cover!(there < -20, "it is easy");
}

#[kani::proof]
#[kani::unwind(8)]
fn everybody_has_the_same_hold_of_their_mind() {
    have_the_same_hold(hold_of_their_mind);
}

/// The levels count before the wits do.
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_fifth_of_both_here_is_noticed() {
    have_the_same_hold(|above, more_wits, immunity| {
        hold_of_their_mind(above + more_wits, 0, immunity)
    });
}
