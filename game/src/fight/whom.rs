//! Whom somebody turns to whose opponent is gone. Whom a monster attacks by itself is
//! [`Prey`](crate::monsters::prey::Prey).

use crate::sight::{View, can_see};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, Feeling, World};

/// Somebody in the room whom they hate, and see: `FindAHatee`. The first is the one who came last.
pub fn hated(scene: &impl View, who: CharacterId) -> Option<CharacterId> {
    let world = scene.world();
    let mut people = world.people(world.room_of(who)?);
    people.find(|other| world.feels(Feeling::Hate, who, *other) && can_see(scene, who, *other))
}

/// Whom they fight, or else somebody in the room who fights them: `FindAnAttacker`.
///
/// It is the one who has been there for longest, unless somebody draws attacks: `PLR_AGGR`. The
/// server goes on to weigh their classes, as `FindVictim` does. But it takes each of them before it
/// has weighed them, so that comes to nothing. That is kept: otherwise clever monsters would turn to
/// those who cast spells, and how hard a monster is, is for the owner of the game to say.
pub fn attacker(world: &World, who: CharacterId) -> Option<CharacterId> {
    let room = world.room_of(who)?;
    if let Some(opponent) = world.opponent(who) {
        return Some(opponent);
    }
    let mut last = None;
    for other in world.people(room) {
        if world.opponent(other) == Some(who) {
            if world.has_chosen(other, PlayerFlags::AGGR) {
                return Some(other);
            }
            last = Some(other);
        }
    }
    last
}
