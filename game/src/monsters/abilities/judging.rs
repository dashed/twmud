//! What a monster finds as it looks at itself, at its enemy and around it. Nothing is drawn here, and nothing
//! changes. [`Occasion`] says of how much use something is then.

use super::Scene;
use super::reckoning::{Occasion, Side, Surroundings, Under};
use crate::effects::race::UNDEAD;
use crate::fight::aims::weapon_kind;
use crate::following::has_place_for_more;
use crate::skills::Skill;
use crate::spells::working::{Around, is_around};
use crate::world::live::{CharacterId, Kind, Slot, World};

/// How much something is worth to `who` now. From 1 on it is of use.
pub fn worth(scene: &impl Scene, who: CharacterId, enemy: Option<CharacterId>, what: Skill) -> i32 {
    now(scene, who, enemy).map_or(0, |now| now.worth(what))
}

/// None if it is gone.
pub(super) fn now(
    scene: &impl Scene,
    who: CharacterId,
    enemy: Option<CharacterId>,
) -> Option<Occasion> {
    let is = |what| is_around(scene, who, what);
    Some(Occasion {
        one: side(scene, who)?,
        other: enemy.and_then(|enemy| side(scene, enemy)),
        around: Surroundings {
            outdoors: is(Around::Outdoors),
            wilderness: is(Around::Wilderness),
            rains: is(Around::Rain),
            is_night: scene.is_night(),
        },
        leads: has_place_for_more(scene.world(), who),
    })
}

fn side(scene: &impl Scene, id: CharacterId) -> Option<Side> {
    let world: &World = scene.world();
    let (is, most) = (world.character(id)?, scene.most(id));
    let (life, energy, traits) = (is.life(), is.energy(), is.traits());
    Some(Side {
        contender: world.contender(id)?,
        flags: world.flags_of(id)?,
        under: Under::those(is.causes().effects()),
        is: traits.flags,
        is_undead: traits.race == UNDEAD,
        levels: life.levels(),
        is_a_player: is.kind() == Kind::Player,
        saving_throws: world.numbers_of(id)?.saving_throws,
        alignment: traits.alignment,
        position: life.position(),
        hit_points: life.hit_points(),
        most_hit_points: most.hit_points,
        mana: energy.mana(),
        movement: energy.movement(),
        most_movement: most.movement,
        attackers: world.attackers(id).count(),
        fights: world.opponent(id).is_some(),
        rides: world.mount(id).is_some(),
        weapon: weapon_kind(world, id),
        has_shield: world.worn(id, Slot::Shield).is_some(),
    })
}
