//! Monsters that live from the dead: `fido` in spec_mobs.c.

use crate::decay;
use crate::find::is_named;
use crate::sight::View;
use crate::sight::can_see;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::live::{CharacterId, Gone, Item, ItemId, Kind, Place};
use crate::world::number::MonsterNumber;

use super::Procedure;

/// Whoever casts "animate dead" makes one of these: `VMOB_ZOM_PET`.
const ZOMBIE: MonsterNumber = MonsterNumber(109);

/// It has a turn, or a round of its fight, and eats the first corpse that lies there. What was in that stays.
/// None if it sees a zombie, which it makes a corpse again: nothing here can do that yet.
pub(super) fn turn(
    scene: &mut (impl Stage + View),
    who: CharacterId,
) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let here = match world.still_there(who) {
        Ok(here) => here,
        Err(gone) => return Some(Err(gone)),
    };
    let goes_on = Some(Ok(Procedure::GoesOn(here)));
    let Some(room) = world.room_of(who).filter(|_| world.is_awake(who)) else {
        return goes_on;
    };
    let is_zombie = |other: CharacterId| {
        let kind = world.character(other).map(|is| is.kind());
        kind == Some(Kind::Monster(ZOMBIE)) && can_see(scene, who, other)
    };
    if world.people(room).any(is_zombie) {
        return None;
    }
    let is_one = |item: &ItemId| world.item(*item).is_some_and(is_corpse);
    let corpse = world.items_in(Place::Room(room)).find(is_one);
    let Some(corpse) = corpse else {
        return goes_on;
    };
    scene.act(&Act::new("$n savagely devours a corpse.", who), To::Room);
    decay::leaves_what_is_inside(scene.world_mut(), corpse);
    Some(Ok(Procedure::Everything(here)))
}

/// `IS_CORPSE`
fn is_corpse(item: &Item) -> bool {
    item.kind.known() == Some(ItemKind::Container)
        && item.values[2] != 0
        && is_named(b"corpse", item.name.as_bytes())
}
