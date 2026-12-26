//! Of how much use something is that a monster can do: the functions `logic_...` of englogic.c, as the table in
//! spelltab.c has them, and `Occasion::worth` in `game::monsters::abilities`.
//!
//! How many there are who fight, follow or have a spell on them, and what a room is like, are answers here. That
//! the `World` gives the same is compared by `abilities::a_monster_does_what_it_does_in_the_server`.

use std::ptr::{from_ref, null};

use game::class::Levels;
use game::effects::change::Flags;
use game::monsters::abilities::{Occasion, Side, Surroundings, Under, stuns_by_level};
use game::skills::{Contender, Skill};
use game::world::code::Coded;
use game::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags};
use game::world::template::Immunity;
use rules::abilities::{CutAbilities, Limit};
use rules::effects::numbers::Numbers;

/// `struct side` in ability.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct There {
    immune: u32,
    resistant: u32,
    susceptible: u32,
    affected: u64,
    more: u64,
    is: u64,
    under: [u64; 6],
    alignment: i32,
    hit_points: i32,
    most_hit_points: i32,
    weapon: i32,
    armor: i16,
    saving_throws: [i16; 5],
    mana: i16,
    movement: i16,
    most_movement: i16,
    levels: [u8; 11],
    level: u8,
    dexterity: i8,
    intelligence: i8,
    wisdom: i8,
    position: i8,
    attackers: i8,
    is_undead: bool,
    is_a_player: bool,
    fights: bool,
    rides: bool,
    is_armed: bool,
    has_shield: bool,
}

/// `struct around` there.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Around {
    outdoors: bool,
    wilderness: bool,
    is_dark: bool,
    leads: bool,
    sky: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Judgment {
    worth: i32,
    by_level: i32,
    disarm: i32,
}

unsafe extern "C" {
    fn cpp_judges(
        one: &There,
        other: *const There,
        around: &Around,
        first: i32,
        last: i32,
        all: *mut Judgment,
    );
}

impl There {
    /// Of more hit points the sums of the server go round their end.
    fn any() -> There {
        const MANY: i32 = 1_000_000_000;
        let one: There = kani::any();
        kani::assume((-MANY..=MANY).contains(&one.hit_points));
        // Nobody can have less than one: `hit_limit`.
        kani::assume((1..=MANY).contains(&one.most_hit_points));
        kani::assume(one.attackers >= 0);
        one
    }

    fn here(&self) -> Side {
        let immunity = Immunity {
            immune: Immunities(self.immune),
            resistant: Immunities(self.resistant),
            susceptible: Immunities(self.susceptible),
        };
        let numbers = Numbers {
            dexterity: self.dexterity,
            intelligence: self.intelligence,
            wisdom: self.wisdom,
            ..Numbers::default()
        };
        Side {
            contender: Contender {
                level: self.level,
                abilities: CutAbilities::of(&numbers, Limit::GodOrMonster),
                armor: self.armor,
                weight: 0,
                height: 0,
                immunity,
            },
            flags: Flags {
                affected: AffectFlags(self.affected),
                more: MoreAffectFlags(self.more),
                immunity,
            },
            under: Under(self.under),
            is: MonsterFlags(self.is),
            is_undead: self.is_undead,
            levels: Levels(self.levels),
            is_a_player: self.is_a_player,
            saving_throws: self.saving_throws,
            alignment: self.alignment,
            position: Coded::from_number(self.position),
            hit_points: self.hit_points,
            most_hit_points: self.most_hit_points,
            mana: self.mana,
            movement: self.movement,
            most_movement: self.most_movement,
            attackers: self.attackers as usize,
            fights: self.fights,
            rides: self.rides,
            weapon: self.is_armed.then_some(self.weapon),
            has_shield: self.has_shield,
        }
    }
}

/// Have both servers judge each thing in this part of the table, of the same two.
fn is_worth_as_much(
    skills: &[Skill],
    rule: impl Fn(&Occasion, Skill) -> i32,
    reaches: impl Fn(&Occasion, Skill, Judgment),
) {
    let (one, other) = (There::any(), kani::any::<bool>().then(There::any));
    let around: Around = kani::any();
    let now = Occasion {
        one: one.here(),
        other: other.map(|other| other.here()),
        around: Surroundings {
            outdoors: around.outdoors,
            wilderness: around.wilderness,
            rains: around.sky >= 2,
            is_night: around.is_dark,
        },
        leads: around.leads,
    };
    const SIZE: usize = Skill::ALL[Skill::ALL.len() - 1].number() as usize + 1;
    // Even where nothing judges a skill, it must have been in the server's table.
    const UNSEEN: Judgment = Judgment {
        worth: i32::MIN,
        by_level: 0,
        disarm: -1,
    };
    let mut all = [UNSEEN; SIZE];
    let first = skills[0].number();
    let last = skills[skills.len() - 1].number();
    // SAFETY: the C++ driver writes entries first through last, indexed by skill number.
    // The highest number is SIZE - 1. No pointer is used after this call.
    unsafe {
        cpp_judges(
            &one,
            other.as_ref().map_or(null(), from_ref),
            &around,
            first.into(),
            last.into(),
            all.as_mut_ptr(),
        );
    }
    for &what in skills {
        let there = all[usize::from(what.number())];
        reaches(&now, what, there);
        let given = what == Skill::Disarm && now.could_disarm();
        assert_eq!(i32::from(given), there.disarm);
        let expected = if there.by_level == 0 {
            there.worth
        } else {
            // Check the whole decision even here. Only the exponential itself
            // is supplied by the table checked against C++ at all 511 differences.
            assert!(matches!(what, Skill::Stun | Skill::Pinch));
            let on = other.expect("stunning requires a target");
            stuns_by_level(i32::from(one.level) - i32::from(on.level))
        };
        assert!(rule(&now, what) == expected);
    }
}

// Split only for Kani. These adjoining slices include every skill, also the ones
// that have no judge or that no monster tries.
const SECOND: usize = 44;
const THIRD: usize = 96;
const FOURTH: usize = 160;

#[kani::proof]
#[kani::unwind(100)]
fn the_last_part_is_worth_as_much() {
    is_worth_as_much(&Skill::ALL[FOURTH..], Occasion::worth, |_, what, there| {
        kani::cover!(there.worth == 2 && what == Skill::Trip, "a trip");
        kani::cover!(there.disarm == 1, "given disarm");
        kani::cover!(
            there.by_level != 0 && what == Skill::Pinch,
            "pinch by level"
        );
    });
}

#[kani::proof]
#[kani::unwind(100)]
fn the_third_part_is_worth_as_much() {
    is_worth_as_much(
        &Skill::ALL[THIRD..FOURTH],
        Occasion::worth,
        |_, what, there| {
            kani::cover!(
                there.worth == 3 && what == Skill::LayHands,
                "a paladin heals"
            );
            kani::cover!(there.by_level != 0 && what == Skill::Stun, "stun by level");
            kani::cover!(
                there.worth == 2 && what == Skill::Vine,
                "vines in the wilderness"
            );
        },
    );
}

#[kani::proof]
#[kani::unwind(100)]
fn the_second_part_is_worth_as_much() {
    is_worth_as_much(
        &Skill::ALL[SECOND..THIRD],
        Occasion::worth,
        |now, what, there| {
            kani::cover!(
                what == Skill::Kick
                    && now.other.is_some_and(|on| on.contender.armor == 110)
                    && there.worth == 3,
                "a kick against poor armor"
            );
            kani::cover!(there.worth == 0 && what == Skill::Kick, "no room to kick");
            kani::cover!(there.worth == 3 && what == Skill::Backstab, "a stab");
            kani::cover!(
                there.worth == 4 && what == Skill::MonsterSummoning,
                "a monster helps"
            );
        },
    );
}

#[kani::proof]
#[kani::unwind(100)]
fn the_first_part_is_worth_as_much() {
    is_worth_as_much(&Skill::ALL[..SECOND], Occasion::worth, |_, what, there| {
        kani::cover!(
            there.worth == 4 && what == Skill::Fireball,
            "fire hurts much"
        );
        kani::cover!(there.worth == -1, "less than nothing");
    });
}

/// Nobody stabs in the back whom they fight already.
#[kani::proof]
#[kani::unwind(16)]
#[kani::should_panic]
fn a_stab_in_a_fight_here_is_noticed() {
    is_worth_as_much(
        &[Skill::Backstab],
        |now, what| {
            let mut now = *now;
            now.one.fights = false;
            now.worth(what)
        },
        |now, _, there| {
            kani::cover!(now.one.fights && there.worth == 0, "already in a fight");
            kani::cover!(there.worth == 3, "a stab");
        },
    );
}
