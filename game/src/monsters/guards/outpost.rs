//! The guard of the outpost in spec_mobs.c.
use crate::calendar::Daytime;
use crate::fight::{self, Blow};
use crate::leaving::{self, Leaver};
use crate::sight::can_see;
use crate::skills::Played;
use crate::sounds::is_deaf;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Gone};
use crate::world::number::MonsterNumber;

use super::{Procedure, Scene, Watch};

const SOLDIER: MonsterNumber = MonsterNumber(21138);
const LIEUTENANT: MonsterNumber = MonsterNumber(21139);

/// Both kinds of soldier disappear by day, even in a fight. By
/// night they attack the best of the visitors, even in their sleep.
pub(in super::super) fn soldier(
    scene: &mut (impl Scene + Played + Daytime),
) -> Option<Result<Procedure, Gone>> {
    let who = scene.player();
    if (5..22).contains(&scene.hour()) {
        scene.act(
            &Act::new("$n slowly fades out of existence.", who),
            To::Room,
        );
        leaving::leaves(scene, Leaver::Monster(who)).ok()?;
        return Some(scene.world().still_there(who).map(Procedure::Everything));
    }
    let enemy = super::intruder(scene, who, Watch::Outpost);
    if scene.is_peaceful_around(who) {
        return Some(scene.world().still_there(who).map(Procedure::GoesOn));
    }
    if let Some(whom) = enemy {
        if !is_deaf(scene.world(), who) {
            let cry = Act::new("$N attacks you with an unholy scream!", whom).towards(who);
            scene.act(&cry, To::Actor);
        }
        return Some(
            scene
                .strikes(who, whom, Blow::Plain)
                .map(Procedure::Everything),
        );
    }
    fights(scene, who)
}

/// The soldiers and the captain go for the master of a monster
/// if they can see them. They call the guard even in silence.
fn fights(scene: &mut (impl Scene + Played), who: CharacterId) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let Some(foe) = world.opponent(who) else {
        return Some(world.still_there(who).map(Procedure::GoesOn));
    };
    if !world.character(foe)?.is_player()
        && let Some(master) = world.leader(foe)
        && can_see(scene, who, master)
    {
        fight::stop(scene, who);
        if let Err(gone) = scene.strikes(who, master, Blow::Plain) {
            return Some(Err(gone));
        }
    }
    super::fights_or_rises(scene, who)?;
    if let Some(enemy) = scene.world().opponent(who) {
        super::come(scene, who, enemy, [SOLDIER, LIEUTENANT]);
    }
    Some(scene.world().still_there(who).map(Procedure::Everything))
}
