//! The shop of a clan where whoever donates something leaves it for all: `SPECIAL(clan_donation_shop)` in
//! spec_rooms.c. It lies in the keep, and whoever buys it gets a copy, as often as anybody wants. No copy is
//! ever in a save.

use crate::carrying::can_let_go;
use crate::commands::{CommandNumber, whole};
use crate::find::{self, Things, Wanted, unseen};
use crate::newcomers::{self, Making};
use crate::player::saving::{Saving, save};
use crate::shops::{BUY, LIST};
use crate::telling::{Act, Telling, To};
use crate::world::live::{CannotPut, CharacterId, Guild, ItemId, Place, Rent, RoomId, World};
use crate::world::number::{ItemNumber, RoomNumber};

const DONATE: CommandNumber = CommandNumber::of("donate");

/// Where these guilds keep what they have. For all others up to the last of these it is the void, and so it is
/// for whoever is in none.
const KEEPS: [(i32, RoomNumber); 3] = [
    (2, RoomNumber(10_423)),
    (4, RoomNumber(10_321)),
    (LAST, RoomNumber(10_623)),
];
const LAST: i32 = 12;
const VOID: RoomNumber = RoomNumber(0);

/// No clan takes these.
const NOT_WANTED: [ItemNumber; 2] = [ItemNumber(22_006), ItemNumber(22_051)];

/// Somebody has typed a command there, and this behind it. Whether that was for the shop.
pub fn command(
    game: &mut (impl Saving + Making),
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if ![BUY, LIST, DONATE].contains(&command) {
        return false;
    }
    match (keep_of(game.world(), who), command) {
        (Err(text), _) => game.tell(who, &text),
        (Ok(keep), BUY) => buys(game, who, keep, whole(argument)),
        (Ok(keep), DONATE) => donates(game, who, keep, whole(argument)),
        (Ok(keep), _) => lists(game, who, keep),
    }
    true
}

/// The room of the guild that they are in, or what they read if there is none.
fn keep_of(world: &World, who: CharacterId) -> Result<RoomId, String> {
    let guild = world.guild_of(who).map_or(1, Guild::number);
    if guild > LAST {
        return Err("Your clan number is invalid.\n\rContact an imm about this.\n\r".into());
    }
    let of_theirs = KEEPS.iter().find(|(of, _)| *of == guild);
    let room = of_theirs.map_or(VOID, |(_, room)| *room);
    world.find_room(room).ok_or_else(|| {
        let text = "For some reason, the following clan number has come up invalid:\n\r";
        format!("{text}\tRoom {}\t\tClan #{}", room.0, guild - 1)
    })
}

fn lists(game: &mut impl Saving, who: CharacterId, keep: RoomId) {
    let world = game.world();
    let there = world.items_in(Place::Room(keep));
    let line = |item| {
        let is = world.item(item).filter(|is| is.cost > 1)?;
        let name = is.short_description.as_bytes();
        Some([format!("{:8} - ", is.cost).as_bytes(), name, b"\n\r"].concat())
    };
    let lines: Vec<_> = there.filter_map(line).collect();
    game.tell(who, "Your clan keep is holding the following items:\n\r");
    game.tell(who, "----------------------------------------------\n\r");
    for line in lines {
        game.tell(who, &line);
    }
}

fn buys(game: &mut (impl Saving + Making), who: CharacterId, keep: RoomId, words: &[u8]) {
    if words.is_empty() {
        return game.tell(who, "You wanted to buy something?\n\r");
    }
    let world = game.world();
    let Some(item) = unseen::item_in(world, Place::Room(keep), Wanted::read(words)) else {
        let text = "There is nothing by that name in your clan's donation room.\n\r";
        return game.tell(who, text);
    };
    if !world.can_hold_more(who) {
        return game.tell(who, "You can't carry any more items!\n\r");
    }
    // What has no price costs nothing.
    let cost = world.item(item).map_or(0, |is| is.cost.max(0));
    if !super::pays(game, who, cost.unsigned_abs()) {
        return game.tell(who, "You can't afford that item!\n\r");
    }
    // It is there, and so are they.
    let Ok(copy) = as_good_a_copy(game, item, who) else {
        return;
    };
    let act = |text| Act::new(text, who).with(copy);
    game.act(&act("$n buys $p."), To::Room);
    game.act(&act("You buy $p."), To::Actor);
}

/// Luck takes nothing away from it, and gives it nothing.
fn as_good_a_copy(
    game: &mut impl Making,
    of: ItemId,
    for_whom: CharacterId,
) -> Result<ItemId, CannotPut> {
    let copy = newcomers::copy(of, Place::Carried(for_whom), &mut game.parts())?;
    let world = game.world_mut();
    let like = world.item(of).map(|of| (of.values, of.effects));
    if let (Some(is), Some(like)) = (world.item_mut(copy), like) {
        (is.values, is.effects) = like;
        is.rent = Rent::NONE;
    }
    Ok(copy)
}

fn donates(game: &mut impl Saving, who: CharacterId, keep: RoomId, words: &[u8]) {
    if words.is_empty() {
        return game.tell(who, "What do you wish to donate?\n\r");
    }
    let found = find::item(game, who, Wanted::read(words), Things::Carried);
    let found = found.and_then(|item| Some((item, game.world().item(item)?)));
    let Some((item, is)) = found else {
        return game.tell(who, "You can't donate what you don't have.\n\r");
    };
    let is_worth_it = is.cost >= 1 && is.rent.number() >= 1;
    let refusal = match () {
        () if NOT_WANTED.contains(&is.number()) => "You honestly think you can donate that?\n\r",
        () if !can_let_go(game, who, item) => "You can't donate it. It's cursed!\n\r",
        () if !is_worth_it => "Try donating something with a bit of value.\n\r",
        () => "",
    };
    if !refusal.is_empty() {
        return game.tell(who, refusal);
    }
    let act = |text| Act::new(text, who).with(item).hidden();
    game.act(&act("$n donates $p to his clan keep."), To::Room);
    let text = "You generously donate $p to your clan keep.";
    game.act(&act(text), To::Actor);
    let _ = game.world_mut().put(item, Place::Room(keep));
    save(game, who, false);
}
