//! Spells that are in a thing which is made for something else: in a weapon that strikes, and in food.
//! What is in a potion, a scroll, a wand or a staff is in [`items`](super::items).

use super::caster::comes_out;
use super::working::{Goal, Magic, Source, Working, is_god};
use crate::skills::Skill;
use crate::telling::{Stage, Telling as _};
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, World};

/// How strong the spells in food are.
const IN_FOOD: u8 = 6;

/// A spell that something lets out by itself. Only a weapon that strikes and food that somebody eats make one,
/// so nobody else casts without all that [`casting`](super::casting) asks.
///
/// ```compile_fail,E0423
/// fn casts(working: game::spells::working::Working<'static>) -> game::spells::Unleashed {
///     game::spells::Unleashed(working)
/// }
/// ```
#[derive(Debug)]
#[must_use = "it has not gone off yet"]
pub struct Unleashed(Working<'static>);

impl Unleashed {
    pub fn working(&self) -> &Working<'static> {
        &self.0
    }

    /// It does what it does. Anybody and anything can be gone after it.
    pub fn goes_off(self, stage: &mut impl Magic) {
        comes_out(stage, self.0);
    }
}

/// Where such spells go off.
pub trait LetsOut {
    /// It [goes off](Unleashed::goes_off).
    fn lets_out(&mut self, spell: Unleashed);
}

/// The spell with this number, as things have it. `None` for a number of nothing, or of a skill.
pub(crate) fn spell(number: impl TryInto<i32>) -> Option<Skill> {
    let spell = Skill::from_number(number.try_into().ok()?);
    spell.filter(|spell| spell.terms().is_cast)
}

/// A weapon has struck, and this spell in it goes off as out of a wand, as strong as whoever struck:
/// `WeaponSpell` in fight.c.
pub(crate) fn of_a_weapon(
    world: &World,
    number: i64,
    by: CharacterId,
    on: CharacterId,
) -> Option<Unleashed> {
    Some(Unleashed(Working {
        spell: spell(number)?,
        level: world.level_of(by),
        source: Source::Wand,
        caster: by,
        on: Some(Goal::Somebody(on)),
    }))
}

/// Somebody has eaten, and this spell in it goes off as out of a potion: `do_eat` in act.obj2.c.
pub(crate) fn of_food(number: i64, who: CharacterId) -> Option<Unleashed> {
    Some(Unleashed(Working {
        spell: spell(number)?,
        level: IN_FOOD,
        source: Source::Potion,
        caster: who,
        on: Some(Goal::Somebody(who)),
    }))
}

/// Whether what somebody has lets no spell out where they are, which everybody reads: `check_nomagic`.
pub(crate) fn fades(stage: &mut impl Stage, who: CharacterId) -> bool {
    let world = stage.world();
    let here = world.room_of(who).filter(|room| {
        let room = world.room(*room);
        room.is_some_and(|room| room.flags.has(RoomFlags::NO_MAGIC))
    });
    let Some(room) = here.filter(|_| !is_god(stage, who)) else {
        return false;
    };
    stage.tell_room(room, "The magic fades away.\n\r", &[]);
    true
}
