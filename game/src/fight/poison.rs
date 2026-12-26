//! Poison that runs through somebody: `drain_life_pulse`.

use rules::flags::AffectFlags;

use super::damage::arrives_at;
use super::{Means, Scene};
use crate::effects::change::On;
use crate::pulse::PulseOfTheHour;
use crate::skills::Skill;
use crate::telling::{Line, Telling};
use crate::world::live::{CharacterId, World};

/// It comes to everybody who is poisoned, each time to those who fight, and each fifth time to all
/// others. Nobody dies of it.
pub fn poison(scene: &mut impl Scene, now: PulseOfTheHour) {
    let is_for_all = now.number().is_multiple_of(5);
    let world = scene.world();
    let all: Vec<_> = world.characters().map(|(who, _)| who).collect();
    for who in all {
        let world = scene.world();
        if !is_for_all && world.opponent(who).is_none() {
            continue;
        }
        for points in doses(world, who) {
            let points = arrives_at(scene, who, who, points, Means::Skill(Skill::Poison));
            if points > 0 {
                let text = b"$CrPoison courses through your veins!$CN\n\r";
                scene.tell(who, Line::Colored(text));
                scene.world_mut().drain_life(who, points);
            }
        }
    }
}

/// How much each poison in them does.
fn doses(world: &World, who: CharacterId) -> Vec<i32> {
    let flags = world.flags_of(who);
    let is_poisoned = flags.is_some_and(|flags| flags.affected.has(AffectFlags::POISON));
    let is = world.character(who).filter(|_| is_poisoned);
    let effects = is.into_iter().flat_map(|is| is.causes().effects().list());
    let poison = Skill::Poison.number() as i16;
    let drains = effects
        .map(|(_, effect)| effect)
        .filter(|effect| effect.of == poison && effect.change.on == On::Poison.number());
    drains.map(|effect| effect.change.by as i32).collect()
}
