//! What Odin keeps for somebody: `pray_for_items` in spec_rooms.c. Whoever prays at his altar gets another one of
//! each thing in the room behind it that is for them, and pays what that is worth, or all that they have.
//!
//! Something is for somebody if `item_for_` and their name is one of the words that describe it more closely.
//! No file has such a thing, but a god can write that on one.

use crate::behind::room_behind;
use crate::commands::CommandNumber;
use crate::newcomers::{self, Making};
use crate::telling::{Act, Telling, To};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Place, World};
use crate::world::number::{ItemNumber, RoomNumber};
use crate::world::template::KindRef;

pub const ALTAR: RoomNumber = RoomNumber(3054);

const PRAY: CommandNumber = CommandNumber::of("pray");

/// Somebody has typed a command at the altar. Whether Odin has heard them.
pub fn hears(game: &mut impl Making, who: CharacterId, command: CommandNumber) -> bool {
    let world = game.world();
    let Some(here) = world.room_of(who).filter(|_| command == PRAY) else {
        return false;
    };
    let things = kept_for(world, who);
    if things.is_empty() {
        return false;
    }
    let kneels = "$n kneels and at the altar and chants a prayer to Odin.";
    game.act(&Act::new(kneels, who), To::Room);
    let light = "You notice a faint light in Odin's eye.";
    game.act(&Act::new(light, who), To::Actor);
    let mut price = 1;
    for kind in things {
        let Ok(new) = newcomers::item(kind, Place::Room(here), &mut game.parts()) else {
            // It is of no kind any more. Nobody pays for those before it either.
            return true;
        };
        let fades = Act::new("$p slowly fades into existence.", who).with(new);
        game.act(&fades, To::Room);
        game.act(&fades, To::Actor);
        // Nobody gets gold for a thing (compat/0370).
        let cost = game.world().item(new).map_or(0, |new| new.cost);
        price += i64::from(cost.max(0));
    }
    pays(game.world_mut(), who, price);
    true
}

/// The kind of each thing for them, once for each time that it says so.
fn kept_for(world: &World, who: CharacterId) -> Vec<KindRef<ItemNumber>> {
    let name = world.character(who).map(|is| &is.about().short_description);
    let is_for = name.map(|name| [b"item_for_", name.as_bytes()].concat());
    let (Some(is_for), Some(store)) = (is_for, room_behind(world, who)) else {
        return Vec::new();
    };
    let things = world.items_in(Place::Room(store));
    let things = things.filter_map(|thing| world.item(thing));
    let kinds = things.flat_map(|thing| {
        let words = thing.extras.iter().map(|extra| extra.keywords.as_bytes());
        let times = words.filter(|words| words.eq_ignore_ascii_case(&is_for));
        times.map(|_| thing.entry())
    });
    kinds.collect()
}

/// Whoever has less gives all that they have.
fn pays(world: &mut World, who: CharacterId, price: i64) {
    let (hand, town) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
    let has = world.gold_in(hand).unwrap_or(0);
    let price = u32::try_from(price.clamp(0, has.max(0))).unwrap_or(0);
    let paid = world.pay(hand, town, price);
    debug_assert_eq!(paid, Ok(()), "they have as much");
}
