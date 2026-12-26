//! The pawnshop: `SPECIAL(pawnshop)` in spec_rooms.c. It gives a little for whatever somebody carries,
//! and nobody sees that again.
//!
//! How many coins it has given so far, which a god can read in the C++ server, is not counted here.

use crate::commands::{CommandNumber, whole};
use crate::find::{self, Things, Wanted};
use crate::gold::MOST_IN_HAND;
use crate::random::Random;
use crate::shops::{BUY, SELL, VALUE};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::ItemFlags;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Item, ItemId, Place};
use crate::world::number::RoomNumber;

/// Where it is.
pub const PAWNSHOP: RoomNumber = RoomNumber(2633);

const CURSED: &str = "You can't let go of it, it must be CURSED!\n\r";
const NOT_CARRIED: &str = "You are not carrying that item!\n\r";

/// Somebody has typed a command in the pawnshop, and this behind it. Whether that was for the shop.
pub fn command(
    scene: &mut impl Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let wanted = whole(argument);
    match command {
        BUY => scene.tell(who, "Sorry bud, I only BUY stuff!"),
        VALUE => values(scene, who, wanted),
        SELL => buys(scene, who, wanted),
        _ => return false,
    }
    true
}

fn values(scene: &mut impl Stage, who: CharacterId, wanted: &[u8]) {
    if wanted.is_empty() {
        return scene.tell(who, "What do you want to value??\n\r");
    }
    let Some(is) = offered(scene, who, wanted).and_then(|item| scene.world().item(item)) else {
        return scene.tell(who, NOT_CARRIED);
    };
    if is.flags.has(ItemFlags::NODROP) {
        return scene.tell(who, CURSED);
    }
    let [least, most] = match is_made_by_players(is) {
        true => [1, 50],
        false => [0.05, 0.15].map(|part| {
            let coins = (f64::from(is.cost) * part) as i64;
            coins.min(most_for(is))
        }),
    };
    let text = format!("I value this item at {least} to {most} coins.'\n\r");
    scene.tell(who, &text);
}

fn buys(scene: &mut impl Stage, who: CharacterId, wanted: &[u8]) {
    if wanted.is_empty() {
        return scene.tell(who, "What do you want to pawn??\n\r");
    }
    let Some(item) = offered(scene, who, wanted) else {
        return scene.tell(who, NOT_CARRIED);
    };
    let world = scene.world();
    let Some(is) = world.item(item) else {
        return;
    };
    let (cost, most, is_made) = (is.cost, most_for(is), is_made_by_players(is));
    if is.flags.has(ItemFlags::NODROP) {
        return scene.tell(who, CURSED);
    }
    if world.items_in(Place::Inside(item)).next().is_some() {
        let text = "Empty your containers before you sell them!\n\r";
        return scene.tell(who, text);
    }
    let has = world.gold_in(Purse::Hand(who)).unwrap_or_default();
    if has > MOST_IN_HAND {
        return scene.tell(who, "My, your pouch is full, visit a bank.\n\r");
    }

    let percent = 5 + scene.random().number(1, 10);
    let mut coins = i64::from(cost) * i64::from(percent) / 100;
    if is_made {
        coins = scene.random().number(1, 50).into();
    }
    let coins = coins.min(most);
    let text = format!("Slick Willy gives you {coins} coins!\n\r");
    scene.tell(who, &text);
    let pawns = Act::new("$n pawns $p.", who).with(item);
    scene.act(&pawns, To::Room);
    let coins = u32::try_from(coins).unwrap_or(0);
    let world = scene.world_mut();
    let paid = world.pay(Purse::Outside(Outside::New), Purse::Hand(who), coins);
    debug_assert!(paid.is_ok(), "a purse that is not full holds {coins} more");
    if paid.is_ok() {
        world.pawnshop_pays(coins);
    }
    world.remove_item(item);
}

fn offered(scene: &impl Stage, who: CharacterId, wanted: &[u8]) -> Option<ItemId> {
    find::item(scene, who, Wanted::read(wanted), Things::Carried)
}

/// Something of level 125 brings 200,000 at most, and other things less: `MAX_MORT`.
fn most_for(item: &Item) -> i64 {
    200_000 * item.level / 125
}

/// What players can make as much of as they like brings only a few coins.
fn is_made_by_players(item: &Item) -> bool {
    matches!(item.number().0, 3050 | 3052 | 3056 | 6641..=6648)
}
