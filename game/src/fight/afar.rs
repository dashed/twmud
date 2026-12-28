//! Something that somebody has thrown or fired comes to somebody in another room: `range_hit` in fight.c.
//!
//! How it gets there, and whether they can try at all, is in `skills::afar`.

use rules::abilities::CutAbilities;
use rules::position::Position;

use super::damage::{damage, name_of};
use super::{Fate, Means, Scene, Strike, get_up_below};
use crate::class::{Class, Levels};
use crate::feelings;
use crate::find::far::seen_ahead;
use crate::movement::origin;
use crate::random::Random;
use crate::skills::dodging;
use crate::telling::{Act, Line, Phrase, Telling, To};
use crate::world::flags::Immunities;
use crate::world::live::{CharacterId, Feeling, ItemId, Place};
use crate::world::number::Direction;

/// Something that is in the air. Whoever has thrown it still has it, until it comes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Missile {
    pub item: ItemId,
    /// Which way it goes.
    pub way: Direction,
    /// Through so many exits it has come: 1 is next door.
    pub rooms: i32,
}

/// What counts of somebody who throws or fires something.
#[derive(Clone, Copy, Debug)]
pub struct Marksman {
    /// None in the body of a monster.
    pub levels: Option<Levels>,
    pub abilities: CutAbilities,
    pub hit_bonus: i16,
    /// Aim checks the immunity of whoever fires. Damage checks the one struck.
    pub is_immune: bool,
}

/// What counts of whom it comes to.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub abilities: CutAbilities,
    pub armor: i16,
    pub is_awake: bool,
    /// They sit, or worse.
    pub is_down: bool,
}

/// Whether it hits, from so many rooms away. The hit bonus counts twice, as in the server.
pub fn finds(random: &mut impl Random, by: &Marksman, mark: &Mark, rooms: i32) -> bool {
    let base = match &by.levels {
        None => 30,
        Some(levels) => {
            let (class, level) = best_for_fighting(levels);
            needs(class, level)
        }
    };
    let down = if mark.is_down { 5 } else { 0 };
    let needs = base - aim_of_strength(by.abilities.strength_step()) - 2 * i32::from(by.hit_bonus)
        + 2 * rooms
        + down;
    let dodges = match mark.is_awake {
        true => i32::from(dodging(&mark.abilities)),
        false => 0,
    };
    let armor = ((i32::from(mark.armor) + dodges) / 10).clamp(-20, 20);
    needs - random.number(1, 20) <= armor && !by.is_immune
}

/// The class that counts when somebody fights, and the level in it: `BestFightingClass`. It is the cleric
/// if they have none.
fn best_for_fighting(levels: &Levels) -> (Class, u8) {
    const ORDER: [Class; 11] = [
        Class::Warrior,
        Class::Paladin,
        Class::Monk,
        Class::Cleric,
        Class::Ranger,
        Class::Bard,
        Class::Thief,
        Class::Mage,
        Class::Shifter,
        Class::Psionicist,
        Class::Druid,
    ];
    for class in ORDER {
        if levels.of(class) > 0 {
            return (class, levels.of(class));
        }
    }
    (Class::Cleric, 0)
}

/// What somebody of this level needs with twenty sides of a die against an armor of 0: `thaco` in
/// constants.c. The table there ends with level 69, and whoever is above it needs nothing.
fn needs(class: Class, level: u8) -> i32 {
    let above = i32::from(level) - 1;
    match (class, level) {
        (_, 0) => 100,
        (_, 70..) => 0,
        (Class::Mage | Class::Psionicist, _) => 35 - above / 5,
        (Class::Cleric | Class::Druid, _) => 35 - above / 4,
        (Class::Warrior | Class::Paladin | Class::Monk | Class::Bard, _) => (35 - above).max(1),
        (Class::Thief | Class::Shifter, 1..=3) => 35,
        (Class::Thief | Class::Shifter, _) => 34 - above / 3,
        (Class::Ranger, 1..=40) => 35 - above / 2,
        (Class::Ranger, _) => (34 - above / 2).max(1),
    }
}

/// What strength adds to the aim: `str_app` in constants.c, by
/// [`strength_step`](CutAbilities::strength_step).
fn aim_of_strength(step: u8) -> i32 {
    match step {
        0 | 1 => -5,
        2 | 3 => -3,
        4 | 5 => -2,
        6 | 7 => -1,
        8..=16 => 0,
        17..=19 => i32::from(step) - 16,
        20 => 5,
        21..=25 => i32::from(step) - 14,
        // 18 and something
        26 | 27 => 2,
        28 | 29 => 3,
        _ => 4,
    }
}

/// It has come to the room where this one is, and hits or misses them. A monster does not forget who has
/// thrown it, and charges if it sees them.
pub fn arrives(scene: &mut impl Scene, by: CharacterId, whom: CharacterId, missile: Missile) {
    let world = scene.world();
    let (Some(thrower), Some(struck)) = (world.contender(by), world.contender(whom)) else {
        return;
    };
    let (Some(is), Some(target)) = (world.character(by), world.character(whom)) else {
        return;
    };
    let (Some(numbers), Some(room)) = (world.numbers_of(by), world.room_of(whom)) else {
        return;
    };
    let marksman = Marksman {
        levels: is.player().map(|_| is.life().levels()),
        abilities: thrower.abilities,
        hit_bonus: numbers.hit_bonus,
        is_immune: thrower.immunity.immune.has(Immunities::PIERCE),
    };
    let mark = Mark {
        abilities: struck.abilities,
        armor: struck.armor,
        is_awake: world.is_awake(whom),
        is_down: !target.life().position().is_above(Position::Sitting),
    };
    let level = i32::from(thrower.level);
    let dice = world.item(missile.item).map_or(0, |item| item.values[1]);
    let name = name_of(world, whom);

    let hits = finds(scene.random(), &marksman, &mark, missile.rooms);
    let place = match hits {
        true => Place::Carried(whom),
        false => Place::Room(room),
    };
    if scene.world_mut().put(missile.item, place).is_err() {
        return;
    }
    let from = origin(missile.way);
    let comes = |how: &'static str| {
        let text = Phrase::from("$p ").then(from).then(how);
        Act::new(text, whom).with(missile.item).hidden()
    };
    if !hits {
        let misses = |text| Act::new(text, by).towards(whom).hidden();
        scene.act(&misses("You missed $N!"), To::Actor);
        scene.act(&misses("$n narrowly misses $N!"), To::Room);
        scene.act(&comes(" narrowly misses you!\n\r"), To::Actor);
        scene.act(&comes(" narrowly misses $n!"), To::Room);
        return charges(scene, whom, by);
    }
    let points = scene.random().dice(dice, level);
    scene.act(&comes(" hits you!\n\r"), To::Actor);
    scene.act(&comes(" hits $n!"), To::Room);
    match damage(scene, by, whom, points, Means::Strike(Strike::Impale)) {
        Fate::Lives => charges(scene, whom, by),
        Fate::Died => {
            if let Some(room) = scene.world().room_of(by) {
                let text = [&name[..], b" is dead! $CwR.I.P.$CN\n\r"].concat();
                scene.tell_room(room, Line::Colored(&text), &[]);
            }
        }
    }
}

/// A monster hates whoever has thrown something at it from now on. If it fights nobody and sees them in
/// one of the six directions, it runs there in the next round.
fn charges(scene: &mut impl Scene, who: CharacterId, whom: CharacterId) {
    let world = scene.world();
    let Some(is) = world.character(who).filter(|is| !is.is_player()) else {
        return;
    };
    if world.character(whom).is_none() {
        return;
    }
    let position = is.life().position();
    let can_run = position.is_above(Position::Sleeping) && !position.is_above(Position::Standing);
    feelings::begin(scene, Feeling::Hate, who, whom);
    let way = seen_ahead(scene, who, whom);
    let world = scene.world();
    let (Some(way), None, true) = (way, world.opponent(who), can_run) else {
        return;
    };
    get_up_below(scene, who, Position::Standing);
    let act = Act::new("$n roars angrily and charges!", who);
    scene.act(&act.hidden(), To::Room);
    // The path can lead back to the same room. Nobody charges themselves.
    let _ = scene.world_mut().charge(who, whom, way);
}
