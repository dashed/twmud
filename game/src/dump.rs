//! The dump: `SPECIAL(dump)` in spec_rooms.c. Whatever lies there is gone as soon as somebody types
//! anything, and the town thanks whoever drops something for it.

use crate::commands::CommandNumber;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Item, Place};
use crate::world::number::RoomNumber;
use crate::{carrying, find, learning, sight};

/// Limbo, where whoever has lost their connection waits, the room for the bodies of those in another one, and
/// the dumps of Sanctuary and of the dwarves.
pub const DUMPS: [RoomNumber; 4] = [
    RoomNumber(1),
    RoomNumber::STORAGE,
    RoomNumber(3030),
    RoomNumber(13547),
];
const DROP: CommandNumber = CommandNumber::of("drop");
/// Below this level somebody learns by it. All others are paid.
const PAID_FROM: u8 = 3;
/// They learn no more than this at once.
const MOST_LEARNED: u32 = 100;

/// Somebody has typed a command in a dump, and this behind it. Whether that was for the dump.
pub fn command(
    game: &mut impl carrying::Scene,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    clears(game, who);
    if command != DROP {
        return false;
    }
    // semguard: -commands-through-interpret -- `interpret` has allowed them this `drop`, and hands it over here
    carrying::drop_things(game, who, argument);
    let worth = clears(game, who);
    if worth > 0 && game.world().character(who).is_some() {
        thanks(game, who, worth);
    }
    true
}

/// All that lies around somebody is gone. How much whoever has dropped it gets for that.
fn clears(game: &mut impl carrying::Scene, who: CharacterId) -> u32 {
    let world = game.world();
    let Some(room) = world.room_of(who) else {
        return 0;
    };
    let all: Vec<_> = world.items_in(Place::Room(room)).collect();
    let mut worth = 0;
    for item in all {
        let world = game.world();
        let Some(is) = world.item(item) else {
            continue;
        };
        worth = with(worth, is);
        let name = find::first_letters(is.name.as_bytes());
        let text = [b"The ", name, b" vanish in a puff of smoke.\n\r"].concat();
        let people: Vec<_> = world.people(room).collect();
        for one in people {
            if sight::can_see_item(game, one, item) {
                game.tell(one, &text);
            }
        }
        game.world_mut().remove_item(item);
    }
    worth
}

/// What it is worth with this one. A scroll, which players make, and what costs nothing set all that came
/// before them back to one coin: nobody is to live on that.
fn with(before: u32, item: &Item) -> u32 {
    let is_scroll = item.kind.known() == Some(ItemKind::Scroll);
    match u32::try_from(item.cost) {
        Ok(cost @ 1..) if !is_scroll => before.saturating_add((cost / 4).clamp(1, 1000)),
        _ => 1,
    }
}

fn thanks(game: &mut impl carrying::Scene, who: CharacterId, worth: u32) {
    let act = |text| Act::new(text, who);
    let theirs = act("You are awarded for outstanding performance.");
    game.act(&theirs, To::Actor);
    let others = act("$n has been awarded for being a good citizen.");
    game.act(&others.hidden(), To::Room);
    if game.world().level_of(who) < PAID_FROM {
        return learning::by_a_good_deed(game, who, worth.min(MOST_LEARNED) as i32);
    }
    let new = Purse::Outside(Outside::New);
    game.world_mut().pay_what_fits(new, who, worth);
}
