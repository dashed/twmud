//! What one effect, or one thing that somebody puts on, changes of them: `affect_modify` in handler.c,
//! when it begins and when it ends.
//!
//! In the server the numbers of somebody change with each of them. In Rust they have their own, and
//! what is seen is worked out from these and all that is there. So this is one round of that sum, and
//! as it holds for any numbers, it holds for the next one too.
//!
//! What they can do is for `skill`. Strength goes by steps, and by at most 12 here, as in `strength`.

use rules::effects::change::{Change, Flags, On};
use rules::effects::numbers::{Numbers, Strength};
use rules::flags::{AffectFlags, Immunities, Immunity, MoreAffectFlags};

/// `struct seen` in change.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Seen {
    flags: u64,
    more_flags: u64,
    born: i64,
    resistant: u32,
    immune: u32,
    susceptible: u32,
    weight: i32,
    height: i32,
    hit: i32,
    steps: i32,
    own_percent: i16,
    percent: i16,
    mana: i16,
    movement: i16,
    armor: i16,
    hit_bonus: i16,
    damage_bonus: i16,
    throws: [i16; 5],
    own_strength: i8,
    strength: i8,
    dexterity: i8,
    intelligence: i8,
    wisdom: i8,
    constitution: i8,
    charisma: i8,
    sex: i8,
    dice: i8,
    sides: i8,
}

unsafe extern "C" {
    fn cpp_change(is: &mut Seen, on: i8, by: i64, flags: i64, begins: bool);
}

impl Seen {
    fn numbers(&self) -> Numbers {
        Numbers {
            strength: Strength {
                points: self.strength,
                percent: self.percent,
            },
            dexterity: self.dexterity,
            intelligence: self.intelligence,
            wisdom: self.wisdom,
            constitution: self.constitution,
            charisma: self.charisma,
            sex: self.sex,
            born: self.born,
            weight: self.weight,
            height: self.height,
            more_mana: self.mana,
            more_movement: self.movement,
            most_hit_points: self.hit,
            armor: self.armor,
            hit_bonus: self.hit_bonus,
            damage_bonus: self.damage_bonus,
            saving_throws: self.throws,
            dice: self.dice,
            sides: self.sides,
            // `shown_guild` in the server looks for it when it is asked.
            guild: 0,
        }
    }

    fn flags(&self) -> Flags {
        Flags {
            affected: AffectFlags(self.flags),
            more: MoreAffectFlags(self.more_flags),
            immunity: Immunity {
                resistant: Immunities(self.resistant),
                immune: Immunities(self.immune),
                susceptible: Immunities(self.susceptible),
            },
        }
    }
}

/// The sums in the server are a `long`, and nothing says what one is beyond its ends. No effect gives as
/// much, and nobody was born as long ago.
const FURTHEST: i64 = 1 << 45;
/// Seconds are years times 25,920, and that the same product goes and comes is dear to prove.
const YEARS: i64 = 1 << 15;
/// `APPLY_STR`
const STRENGTH: i8 = 1;
/// `APPLY_SAVE_ALL`
const THROWS: i8 = 25;

/// Anything that can stand there for this place.
fn amount(on: i8) -> i64 {
    match On::of(on) {
        On::Affected | On::More | On::Resistant | On::Immune | On::Susceptible => kani::any(),
        On::Age => kani::any_where(|by| (-YEARS..=YEARS).contains(by)),
        _ => kani::any_where(|by| (-FURTHEST..=FURTHEST).contains(by)),
    }
}

/// It begins, and then it ends.
fn it_changes_the_same(on: i8, by: i64, rule: impl Fn(Numbers, Change) -> Numbers) {
    let flags = kani::any();
    let change = Change { on, by, flags };
    let mut there: Seen = kani::any();
    // Nothing changes their strength yet.
    there.steps = 0;
    (there.own_strength, there.own_percent) = (there.strength, there.percent);
    kani::assume(-FURTHEST <= there.born && there.born <= FURTHEST);
    let (own, had) = (there.numbers(), there.flags());

    unsafe { cpp_change(&mut there, on, change.by, change.flags, true) };
    let mut here = rule(own, change);
    here.guild = 0;
    kani::cover!(here != own && change.by < 0, "less of it");
    kani::cover!(here == own && change.by != 0, "nothing of it");
    assert!(there.numbers() == here);
    assert!(there.flags() == had.with(change.flags()));

    unsafe { cpp_change(&mut there, on, change.by, change.flags, false) };
    assert!(there.numbers() == own);
    assert!(there.flags() == had.without(change.flags()));
}

fn changed(own: Numbers, change: Change) -> Numbers {
    own.changed(&[change])
}

/// Each number of steps by itself: the solver has far less to do when it knows how many.
#[kani::proof]
#[kani::unwind(36)]
fn up_to_12_steps_of_strength_begin_and_end_the_same() {
    for by in -12..=12 {
        it_changes_the_same(STRENGTH, by, changed);
    }
}

/// All 256 places but strength.
#[kani::proof]
#[kani::unwind(36)]
fn whatever_begins_or_ends_changes_the_same() {
    let on = kani::any_where(|on| *on != STRENGTH);
    it_changes_the_same(on, amount(on), changed);
}

#[kani::proof]
#[kani::unwind(36)]
#[kani::should_panic]
fn a_throw_too_few_here_is_noticed() {
    it_changes_the_same(THROWS, amount(THROWS), |own, change| {
        let mut here = changed(own, change);
        here.saving_throws[4] = own.saving_throws[4];
        here
    });
}
