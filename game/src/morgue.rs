//! The morgue: `SPECIAL(morgue_shops)` in spec_rooms.c. The corpses of players wait in the room behind it,
//! which no exit leads to, and whoever was in one can buy it back.

use crate::commands::{CommandNumber, first_that_counts};
use crate::fight::OF_A_PLAYER;
use crate::find::{Wanted, is_named, unseen};
use crate::shops::{BUY, LIST};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Place, RoomId, World};
use crate::world::number::RoomNumber;

/// Where it is.
pub const MORGUE: RoomNumber = RoomNumber(3031);

/// Among the values of a corpse, what it costs here: a tenth of what an inn with the
/// [rates of the morgue](crate::rent::Rates::MORGUE) asks for all that is in it, and one coin. When it is
/// bought this is as with others.
pub(crate) const PRICE: usize = 3;

/// Somebody has typed a command in the morgue, and this behind it. Whether that was for its keeper.
pub fn command(
    scene: &mut impl Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    match command {
        LIST => lists(scene, who),
        BUY => sells(scene, who, argument),
        _ => return false,
    }
    true
}

/// The next room by number: where a shop has what it sells.
fn room_behind(world: &World, who: CharacterId) -> Option<RoomId> {
    let here = world.room(world.room_of(who)?)?.number();
    world.find_room(RoomNumber(here.0 + 1))
}

fn lists(scene: &mut impl Stage, who: CharacterId) {
    let text = "The Morgue Keeper says \"I am currently storing the following corpses:\"\n\r";
    scene.tell(who, text);
    let world = scene.world();
    let corpses = room_behind(world, who).into_iter();
    let corpses = corpses.flat_map(|room| world.items_in(Place::Room(room)));
    let line = |corpse| {
        let is = world.item(corpse)?;
        let price = format!("{:8} - ", is.values[PRICE]);
        Some([price.as_bytes(), is.name.as_bytes(), b"\n\r"].concat())
    };
    let lines: Vec<_> = corpses.filter_map(line).collect();
    for line in lines {
        scene.tell(who, &line);
    }
}

fn sells(scene: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    let world = scene.world();
    let behind = room_behind(world, who).map(Place::Room);
    let corpse = behind.and_then(|room| unseen::item_in(world, room, Wanted::read(&word)));
    let corpse = corpse.and_then(|corpse| Some((corpse, world.item(corpse)?)));
    let Some((corpse, is)) = corpse else {
        let text = "The Morgue Keper says \"There is no such corpse!\"\n\r";
        return scene.tell(who, text);
    };
    if !is_named(unseen::real_names(world, who), is.name.as_bytes()) {
        let text = "The Morgue Keeper says \"Sorry, but I can only release the remains to the \
                    immediate family.\"\n\r";
        return scene.tell(who, text);
    }
    // A price below nothing is one that a god has set, and nobody gets gold for a corpse.
    let price = u32::try_from(is.values[PRICE]).unwrap_or(0);
    let world = scene.world_mut();
    let (hand, town) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
    if world.pay(hand, town, price).is_err() {
        let text = "The Morgue Keeper tells you \"You don't have enough gold!\"\n\r";
        return scene.tell(who, text);
    }
    if let Some(is) = world.item_mut(corpse) {
        is.values[PRICE] = OF_A_PLAYER;
    }
    // Whoever pays is there, and no corpse is in itself.
    let _ = world.put(corpse, Place::Carried(who));
    let text = "The Morgue Keeper tells you \"Ya'll come back now, ya here? Muahahaha.\"\n\r";
    scene.tell(who, text);
    let text = "The Morgue Keeper rolls your corpse out on a guerny and hands it over to you.";
    scene.act(&Act::new(text, who), To::Actor);
    scene.act(&Act::new("$n bought $s corpse back.", who), To::Room);
}
