//! How much somebody can have, and how much of it comes back in an hour: `hit_limit`, `mana_limit` and
//! `move_limit` in limits.c, `hit_gain`, `mana_gain` and `move_gain` in periodic.c.
//!
//! Which room, which age and which skill somebody has, the caller finds out: `recovery::body`.

use game::class::{Class, ClassSet, Classes, Levels};
use game::recovery::amounts::Body;
use game::world::code::Coded;
use game::world::flags::{AffectFlags, MonsterFlags, RoomFlags};

use crate::chance::Chance;

/// `struct somebody` in recovery.c.
#[repr(C)]
#[derive(Clone, Copy)]
struct Somebody {
    flags: u64,
    affected: u64,
    room_flags: i64,
    hit: i32,
    race: i16,
    years: i16,
    month: i16,
    mana: i16,
    movement: i16,
    classes: u16,
    position: i8,
    full: i8,
    thirst: i8,
    sector: i8,
    /// This and the skill of meditation, as they count: the C++ side writes them.
    constitution: i8,
    level: u8,
    meditation: u8,
    /// How often they have read something.
    told: u8,
    levels: [u8; Class::ALL.len()],
}

type Draws = Chance<3>;
type There = unsafe extern "C" fn(&mut Somebody, &mut Draws) -> i32;

unsafe extern "C" {
    fn cpp_most_hit_points(who: &mut Somebody, chance: &mut Draws) -> i32;
    fn cpp_most_mana(who: &mut Somebody, chance: &mut Draws) -> i32;
    fn cpp_most_movement(who: &mut Somebody, chance: &mut Draws) -> i32;
    fn cpp_hit_gain(who: &mut Somebody, chance: &mut Draws) -> i32;
    fn cpp_mana_gain(who: &mut Somebody, chance: &mut Draws) -> i32;
    fn cpp_movement_gain(who: &mut Somebody, chance: &mut Draws) -> i32;
}

/// The most that age gives, in either table. A save can say that somebody has as many hit points as an
/// `int` holds, and then the sum in the server goes over its end.
const BY_AGE: i32 = 18;

fn anybody() -> Somebody {
    let who = Somebody {
        flags: kani::any(),
        affected: kani::any(),
        room_flags: kani::any(),
        hit: kani::any(),
        race: kani::any(),
        years: kani::any(),
        month: kani::any(),
        mana: kani::any(),
        movement: kani::any(),
        classes: kani::any(),
        position: kani::any(),
        full: kani::any(),
        thirst: kani::any(),
        sector: kani::any(),
        constitution: 0,
        level: kani::any(),
        meditation: 0,
        told: 0,
        levels: kani::any(),
    };
    kani::assume(who.hit <= i32::MAX - BY_AGE);
    // The server gives more in month 15, and its year has twelve.
    kani::assume((0..12).contains(&who.month));
    who
}

impl Somebody {
    fn body(&self) -> Body {
        let flags = MonsterFlags(self.flags);
        Body {
            is_player: !flags.has(MonsterFlags::ISNPC),
            flags,
            affected: AffectFlags(self.affected),
            position: Coded::from_number(self.position),
            classes: Classes {
                set: ClassSet(self.classes),
                levels: Levels(self.levels),
            },
            level: self.level,
            race: self.race,
            age: self.years,
            constitution: self.constitution as u8,
            meditation: self.meditation,
            is_hungry: self.full == 0,
            is_thirsty: self.thirst == 0,
            sector: Coded::from_number(self.sector),
            is_outside: self.room_flags & RoomFlags::INDOORS.0 as i64 == 0,
            most_hit_points: self.hit,
            more_mana: self.mana,
            more_movement: self.movement,
        }
    }
}

/// One of the six for anybody, with whatever is drawn. Both ask for the same random numbers, in the
/// same order.
fn is_the_same(there: There, here: impl Fn(&Body, &mut Draws) -> (i32, bool)) -> (Body, i32) {
    is_the_same_for(anybody(), there, here)
}

fn is_the_same_for(
    mut who: Somebody,
    there: There,
    here: impl Fn(&Body, &mut Draws) -> (i32, bool),
) -> (Body, i32) {
    let mut chance = Draws::up_to(101);
    let mut same_chance = chance;
    let result = unsafe { there(&mut who, &mut same_chance) };
    let body = who.body();
    assert!(here(&body, &mut chance) == (result, who.told == 1));
    assert!(who.told <= 1);
    assert!(chance == same_chance);
    kani::cover!(body.is_player, "a player");
    (body, result)
}

#[kani::proof]
#[kani::unwind(18)]
fn everybody_can_have_as_many_hit_points() {
    let (body, most) = is_the_same(cpp_most_hit_points, |body, _| {
        (body.most_hit_points(), false)
    });
    kani::cover!(body.most_hit_points < 0 && most == 1, "less than nothing");
    kani::cover!(most == body.most_hit_points + 17, "at the best age");
}

#[kani::proof]
#[kani::unwind(18)]
fn everybody_can_have_as_much_mana() {
    let (body, most) = is_the_same(cpp_most_mana, |body, _| (body.most_mana().into(), false));
    kani::cover!(body.classes.set.0 == 0 && most == 100, "no class");
    kani::cover!(most == i32::from(i16::MAX), "more than fits");
}

#[kani::proof]
#[kani::unwind(18)]
fn everybody_can_have_as_much_movement() {
    let (body, most) = is_the_same(cpp_most_movement, |body, _| {
        (body.most_movement().into(), false)
    });
    kani::cover!(
        !body.is_played() && most == -60,
        "a pack animal among dwarfs"
    );
    kani::cover!(most == i32::from(i16::MIN), "less than fits");
}

#[kani::proof]
#[kani::unwind(18)]
fn as_many_hit_points_come_back() {
    let (body, gain) = is_the_same(cpp_hit_gain, |body, chance| {
        let gain = body.hit_gain(chance);
        (gain.points as i32, gain.feels_at_home)
    });
    kani::cover!(!body.is_player && gain == 65, "a strong monster");
    kani::cover!(gain > 1 << 29, "a druid of whom a save says too much");
}

#[kani::proof]
#[kani::unwind(18)]
fn as_much_mana_comes_back() {
    // The server multiplies the age by .60, which is dear to prove: five minutes for all that a save can
    // say. These are 84 of our years.
    let years = kani::any_where(|years| (-4096..4096).contains(years));
    let who = Somebody { years, ..anybody() };
    let (body, gain) = is_the_same_for(who, cpp_mana_gain, |body, chance| {
        (body.mana_gain(chance) as i32, false)
    });
    kani::cover!(gain > 5_000, "a very old one");
    kani::cover!(gain == 0 && body.more_mana < 0, "a druid without any");
}

#[kani::proof]
#[kani::unwind(18)]
fn as_much_movement_comes_back() {
    let (body, gain) = is_the_same(cpp_movement_gain, |body, chance| {
        (body.movement_gain(chance) as i32, false)
    });
    kani::cover!(!body.is_played() && gain == 50, "a steed");
    kani::cover!(gain == 0 && body.more_movement < 0, "a druid without any");
}

#[kani::proof]
#[kani::unwind(18)]
#[kani::should_panic]
fn one_wrong_constitution_here_is_noticed() {
    is_the_same(cpp_movement_gain, |body, chance| {
        let gain = body.movement_gain(chance) as i32;
        (gain + i32::from(body.constitution == 17), false)
    });
}
