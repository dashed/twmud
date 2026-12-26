//! The spell that says where things of a name are, in all the world.

use super::working::{Magic, Working, reads};
use crate::find::is_named;
use crate::sight::can_see_item;
use crate::telling::{Line, Telling, name};
use crate::world::live::{CharacterId, ItemId, Place};

/// One line for each thing with this name that the caster would see, the newest first, and no
/// more than half as many as the level. Even the weakest caster hears of one.
pub(super) fn carry_out(stage: &mut impl Magic, working: &Working, wanted: &[u8]) {
    let caster = working.caster;
    let mut text = b"You call upon the spirits of the dead to tell you where ".to_vec();
    text.extend(wanted);
    text.extend(b" is located.\n\r");
    stage.tell(caster, Line::Colored(&text));

    let most = usize::from(working.level / 2);
    let is_meant = |id: &ItemId| {
        let item = stage.world().item(*id);
        item.is_some_and(|item| is_named(wanted, item.name.as_bytes()))
            && can_see_item(stage, caster, *id)
    };
    let all = stage.world().items().map(|(id, _)| id).filter(is_meant);
    let found: Vec<ItemId> = all.take(most.max(1)).collect();
    for item in &found {
        if let Some(line) = whereabouts(stage, caster, *item) {
            stage.tell(caster, Line::Plain(&line));
        }
    }
    if found.len() >= most {
        reads(stage, caster, "You are very confused.\n\r");
    }
    if found.is_empty() {
        reads(stage, caster, "No such object.\n\r");
    }
}

/// None if whoever has it is called nothing at all.
fn whereabouts(stage: &impl Magic, caster: CharacterId, item: ItemId) -> Option<Vec<u8>> {
    let world = stage.world();
    let called = |item| {
        let item = world.item(item);
        item.map_or(&b""[..], |item| item.short_description.as_bytes())
    };
    let had = |by: &str, who| {
        let name = name(stage, who, caster);
        (!name.is_empty()).then(|| [by.as_bytes(), name].concat())
    };
    let place = match world.place(item) {
        Some(Place::Carried(who)) => had("carried by ", who)?,
        Some(Place::Worn(who, _)) => had("equipped by ", who)?,
        Some(Place::Inside(other)) => [b"in ", called(other)].concat(),
        Some(Place::Room(room)) => {
            let room = world.room(room)?;
            [b"in ", room.name.as_bytes()].concat()
        }
        Some(Place::Lot(_)) | None => b"in use but uncertain.".to_vec(),
    };
    Some([called(item), b" ", &place, b".\n\r"].concat())
}
