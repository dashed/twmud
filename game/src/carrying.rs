//! What somebody picks up and lets go: `get`, `drop`, `put` and `donate` of act.obj1.c of the C++ server,
//! and `junk` of act.other.c.
//!
//! Which things are meant is asked in [`Each`], where each of them is belongs to the
//! [`World`](crate::world::live::World), and gold in a pile is moved by its `gather` and `new_pile` alone.
//! Here is what stops somebody, and what everybody reads.

use crate::channels::log::{all_gods_read, the_file_has};
use crate::commands::{CommandNumber, first_that_counts, number, whole};
use crate::find::{self, Asked, Each, Things, Wanted, first_letters};
use crate::following;
use crate::gold;
use crate::looking::{self, Eyes};
use crate::newcomers::{Making, Parts};
use crate::player::saving::{Saving, save};
use crate::program::{Handled, is_number};
use crate::sight::{can_see_item, is_immortal};
use crate::telling::{Act, Other, Phrase, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, ItemFlags, PlayerFlags, WearFlags};
use crate::world::live::money::{Coins, Purse};
use crate::world::live::{CharacterId, Corpse, ItemId, Place, RoomId, World};
use crate::world::number::RoomNumber;
use crate::world::trust;

/// The bit of the second value of a container that says that it is closed: `CONT_CLOSED`.
const CLOSED: i32 = 1 << 2;
/// Where the chests are for what somebody donates: `DONATION_ROOM`.
pub const DONATIONS: RoomNumber = RoomNumber(2625);
/// The commands with which somebody gets something: `get` and `take`.
const GETS: [CommandNumber; 2] = [CommandNumber::of("get"), CommandNumber::of("take")];

/// Whatever gives, takes, puts on or takes off a thing says so here.
pub trait Handling: Stage {
    /// Runs the programs that a thing has for this. After it anybody and anything can be gone. If one of
    /// the two is gone already, nothing runs.
    fn handled(&mut self, who: CharacterId, item: ItemId, how: Handled);

    /// If this is a trap it may go off. Whether it has, whatever that did: `CheckForAnyTrap`.
    fn springs(&mut self, who: CharacterId, item: ItemId) -> bool;
}

/// What else happens when somebody takes a thing.
pub trait Scene: Making + Saving + Eyes + Handling {}

/// What somebody takes out of a corpse without asking for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loot {
    Everything,
    Gold,
}

/// Somebody types `get` and this behind it: `do_get`.
pub fn get(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (what, rest) = first_that_counts(argument);
    let (from, _) = first_that_counts(rest);
    match (&what[..], &from[..]) {
        (b"", _) => game.tell(who, "Get what?\n\r"),
        (what, b"") => get_from_the_floor(game, who, Asked::read(what)),
        (b"all", b"all") => game.tell(who, "You must be joking?!\n\r"),
        (_, b"all") => {
            let text = "You can't take a thing from more than one container.\n\r";
            game.tell(who, text);
        }
        (what, from) => get_out_of(game, who, what, from),
    }
}

/// Take the things named on the floor, also on the elf's rounds.
pub(crate) fn get_from_the_floor(game: &mut impl Scene, who: CharacterId, asked: Asked<'_>) {
    let world = game.world();
    let Some(room) = world.room_of(who) else {
        return;
    };
    let mut each = Each::of(world, who, asked, Place::Room(room));
    let found = match asked.name() {
        None => all(game, who, &mut each, None).is_some(),
        Some(_) => some(game, who, &mut each, None).is_some(),
    };
    match asked.name() {
        // Also when they could take nothing of it.
        None if found => game.tell(who, "OK.\n\r"),
        None => game.tell(who, "You see nothing here.\n\r"),
        Some(_) if found => {}
        Some(name) => game.tell(who, &[b"You don't see ", name, b"\n\r"].concat()),
    }
}

fn get_out_of(game: &mut impl Scene, who: CharacterId, what: &[u8], from: &[u8]) {
    let holder = find::item(game, who, Wanted::read(from), Things::AtHand);
    let is = holder.and_then(|holder| game.world().item(holder));
    let (Some(holder), Some(is)) = (holder, is) else {
        let text = [b"You do not see or have the ", from, b".\n\r"].concat();
        return game.tell(who, &text);
    };
    let name = is.short_description.as_bytes().to_vec();
    if is.kind.known() != Some(ItemKind::Container) {
        return game.tell(who, &[&name[..], b" is not a container.\n\r"].concat());
    }
    let asked = Asked::read(what);
    if has_some_of(game, who, asked, holder) {
        return;
    }
    let text = match asked.name() {
        None => [b"You do not see anything in ", &name[..], b".\n\r"].concat(),
        Some(wanted) => [&name[..], b" does not contain the ", wanted, b".\n\r"].concat(),
    };
    game.tell(who, &text);
}

/// They take this out of the corpse of somebody whom they have killed, and never out of another one of the
/// same name: `get_out_of`. If there is nothing of it they read nothing.
pub fn loots(game: &mut impl Scene, who: CharacterId, what: Loot, corpse: ItemId) {
    let world = game.world();
    let Some(is) = world.item(corpse) else {
        return;
    };
    let is_there = world
        .room_of(who)
        .is_some_and(|room| world.place(corpse) == Some(Place::Room(room)));
    if !is_there || !can_see_item(game, who, corpse) {
        let name = first_letters(is.name.as_bytes());
        let text = [b"You do not see or have the ", name, b".\n\r"].concat();
        return game.tell(who, &text);
    }
    let what: &[u8] = match what {
        Loot::Everything => b"all",
        Loot::Gold => b"all.gold-coins",
    };
    has_some_of(game, who, Asked::read(what), corpse);
}

/// They take what they mean out of this. Whether there is any of it, also if they cannot have it.
fn has_some_of(game: &mut impl Scene, who: CharacterId, asked: Asked<'_>, holder: ItemId) -> bool {
    let robbed = game.world().item(holder);
    let robbed = robbed.map_or_else(Vec::new, |is| is.short_description.as_bytes().to_vec());
    let mut each = Each::of(game.world(), who, asked, Place::Inside(holder));
    let has_last = match asked.name() {
        None => all(game, who, &mut each, Some(holder)),
        Some(_) => some(game, who, &mut each, Some(holder)),
    };
    if has_last == Some(true)
        && let Some([own, _]) = robber_and_robbed(game.world(), who, holder)
    {
        let text = [b"PLAYER LOOT:  ", own, b" just looted from ", &robbed].concat();
        all_gods_read(game, &text);
    }
    has_last.is_some()
}

/// They try to get everything that they see there. Whether they have got the last of it, and None if that is
/// nothing.
fn all(
    game: &mut impl Scene,
    who: CharacterId,
    each: &mut Each<'_>,
    holder: Option<ItemId>,
) -> Option<bool> {
    let mut found = None;
    while let Some(item) = each.next(game) {
        if can_see_item(game, who, item) {
            found = Some(gets(game, who, item, holder));
        }
    }
    found
}

/// The same for what has a name, but no more after the first that they do not get.
fn some(
    game: &mut impl Scene,
    who: CharacterId,
    each: &mut Each<'_>,
    holder: Option<ItemId>,
) -> Option<bool> {
    let mut found = None;
    while let Some(item) = each.next(game) {
        found = Some(gets(game, who, item, holder));
        if found == Some(false) {
            break;
        }
    }
    found
}

/// Whether they have it: `try_to_get`. If not, they have read why.
fn gets(game: &mut impl Scene, who: CharacterId, item: ItemId, holder: Option<ItemId>) -> bool {
    let is = holder.and_then(|holder| game.world().item(holder));
    if let Some(is) = is.filter(|is| is.values[1] & CLOSED != 0) {
        let text = [is.short_description.as_bytes(), b" is closed.\n\r"].concat();
        game.tell(who, &text);
        return false;
    }
    if !take(game, who, item) {
        return false;
    }
    let (theirs, others) = match holder {
        Some(_) => ("You get $p from $P.", "$n gets $p from $P."),
        None => ("You get $p.", "$n gets $p."),
    };
    let act = |text| {
        let act = Act::new(text, who).with(item);
        act.other(holder.map_or(Other::Nothing, Other::Item))
    };
    game.act(&act(theirs), To::Actor);
    game.act(&act(others).hidden(), To::Room);
    let world = game.world();
    let robbed = holder.and_then(|holder| robber_and_robbed(world, who, holder));
    if let Some(([own, of], is)) = robbed.zip(world.item(item)) {
        let what = is.short_description.as_bytes();
        let text = [
            b"CORPSE LOOT:  ",
            own,
            b" just got ",
            what,
            b" the corpse of ",
            of,
            b".",
        ];
        let text = text.concat();
        the_file_has(game, &text);
    }
    match game.world_mut().gather(item, who) {
        Ok(coins) => has_found(game, who, coins),
        // It is no gold, but for a pile for which they have no room, and that is asked before.
        Err(_) => game.handled(who, item, Handled::Taken),
    }
    true
}

/// The own name of this one and of the player whose corpse this is, if that is another one. The log has it.
fn robber_and_robbed(world: &World, who: CharacterId, corpse: ItemId) -> Option<[&[u8]; 2]> {
    let Some(Corpse::OfPlayer(of)) = world.item(corpse)?.corpse() else {
        return None;
    };
    let names = [world.name_of(world.who_is(who))?, of.as_bytes()];
    (names[0] != names[1]).then_some(names)
}

/// Whether somebody has the level for a thing. If not, they read so: `IsLevelOk`.
pub fn may_use(game: &mut impl Stage, who: CharacterId, item: ItemId) -> bool {
    let world = game.world();
    let (Some(is), Some(thing)) = (world.character(who), world.item(item)) else {
        return false;
    };
    let may = i64::from(is.life().level()) >= thing.level || is_immortal(is, &world.rank(who));
    if !may {
        let text = "You feel far too puny to use $p.";
        game.act(&Act::new(text, who).with(item), To::Actor);
    }
    may
}

/// `get` and `palm` ask the same questions in this order before taking the item.
/// What happens once they have it belongs to the command.
pub(crate) fn take(game: &mut impl Handling, who: CharacterId, item: ItemId) -> bool {
    if !may_use(game, who, item) || game.springs(who, item) {
        return false;
    }
    if let Some(text) = why_not(game, who, item) {
        game.tell(who, &text);
        return false;
    }
    game.world_mut().put(item, Place::Carried(who)).is_ok()
}

/// What keeps somebody from having this with them, if anything does: `try_to_get_object`.
fn why_not(game: &impl Handling, who: CharacterId, item: ItemId) -> Option<Vec<u8>> {
    let world = game.world();
    let thing = world.item(item)?;
    let of_it = |text: &[u8]| Some([thing.short_description.as_bytes(), text].concat());
    if !world.can_hold_more(who) {
        return of_it(b" : You can't carry that many items.\n\r");
    }
    // They carry it already with what it is in.
    let holder = match world.place(item) {
        Some(Place::Inside(holder)) => world.place(holder),
        _ => None,
    };
    if holder != Some(Place::Carried(who)) && !world.can_lift(who, item) {
        return of_it(b" : You can't carry that much weight.\n\r");
    }
    let is_saint = world.rank(who).trust >= trust::SAINT;
    if !thing.wear.has(WearFlags::TAKE) && !is_saint {
        return Some(b"You can't take that!\n\r".to_vec());
    }
    let coins = world.gold_in(Purse::Pile(item))?;
    let has = world.gold_in(Purse::Hand(who))?;
    if !gold::fits(has, coins, is_saint) {
        let text = "You can't possible carry any more coins!  Visit the bank.\n\r";
        return Some(text.as_bytes().to_vec());
    }
    None
}

/// They have got so many coins, and share them if they always do.
fn has_found(game: &mut impl Scene, who: CharacterId, coins: u32) {
    game.tell(who, &format!("There was {coins} coins.\n\r"));
    let world = game.world();
    let has = world.gold_in(Purse::Hand(who)).unwrap_or_default();
    let is_watched = world.rank(who).trust < trust::IMPLEMENTOR;
    if has > 500_000 && coins > 100_000 && is_watched {
        let name = world.name_of(world.who_is(who)).unwrap_or_default();
        let text = [name, format!(" just got {coins} coins").as_bytes()].concat();
        all_gods_read(game, &text);
    }
    let world = game.world();
    let flags = world.flags_of(who).unwrap_or_default().affected;
    if world.has_chosen(who, PlayerFlags::AUTOSPLIT) && flags.has(AffectFlags::GROUP) {
        following::split(game, who, format!(" {coins}").as_bytes());
    }
}

/// Somebody types `drop` and this behind it: `do_drop`.
pub fn drop_things(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (first, rest) = first_that_counts(argument);
    // No word at all is a number, too: `is_number`.
    if is_number(&first) {
        let what = whole(rest);
        return drop_coins(game, who, number(&first).unwrap_or(0), what);
    }
    drop_items(game, who, Asked::read(whole(argument)));
}

/// Drop the things named, saving after the last item program.
pub(crate) fn drop_items(game: &mut impl Scene, who: CharacterId, asked: Asked<'_>) {
    let mut each = Each::of(game.world(), who, asked, Place::Carried(who));
    match asked {
        Asked::Everything => drop_all(game, who, &mut each),
        _ => drop_some(game, who, &mut each),
    }
    // If they cannot be, their last save has it, and so has the floor.
    save(game, who, false);
}

fn drop_coins(game: &mut impl Scene, who: CharacterId, coins: i32, what: &[u8]) {
    let is_gold = |word: &[u8]| what.eq_ignore_ascii_case(word);
    if !is_gold(b"coins") && !is_gold(b"coin") {
        return game.tell(who, "Sorry, you can't do that (yet)...\n\r");
    }
    let Ok(coins) = u32::try_from(coins) else {
        return game.tell(who, "Sorry, you can't do that!\n\r");
    };
    if coins == 0 {
        return game.tell(who, "OK.\n\r");
    }
    let floor = game.world().room_of(who).map(Place::Room);
    let Parts { world, random, .. } = game.parts();
    let pile = Coins::new(coins)
        .zip(floor)
        .map(|(coins, floor)| world.new_pile(Purse::Hand(who), coins, floor, random));
    if !matches!(pile, Some(Ok(_))) {
        return game.tell(who, "You haven't got that many coins!\n\r");
    }
    game.tell(who, "OK.\n\r");
    game.act(&Act::new("$n drops some gold.", who), To::Room);
    // If they cannot be, their last save has it, and so has the floor.
    save(game, who, false);
}

fn drop_all(game: &mut impl Scene, who: CharacterId, each: &mut Each<'_>) {
    let mut has_read = false;
    while let Some(item) = each.next(game) {
        let is_seen = can_see_item(game, who, item);
        let name = short(game, item);
        if can_let_go(game, who, item) {
            let name = if is_seen { &name[..] } else { b"something" };
            lets_go(game, who, item, name);
            has_read = true;
        } else if is_seen {
            let text = [b"You can't drop  ", &name[..], b", it must be CURSED!\n\r"].concat();
            game.tell(who, &text);
            has_read = true;
        }
    }
    if !has_read {
        game.tell(who, "You do not seem to have anything.\n\r");
    }
}

fn drop_some(game: &mut impl Scene, who: CharacterId, each: &mut Each<'_>) {
    while let Some(item) = each.next(game) {
        if !can_let_go(game, who, item) {
            return game.tell(who, "You can't drop it, it must be CURSED!\n\r");
        }
        let name = short(game, item);
        lets_go(game, who, item, &name);
    }
    if each.is_short() {
        game.tell(who, "You do not have that item.\n\r");
    }
}

fn lets_go(game: &mut impl Scene, who: CharacterId, item: ItemId, name: &[u8]) {
    let Some(room) = game.world().room_of(who) else {
        return;
    };
    game.tell(who, &[b"You drop ", name, b".\n\r"].concat());
    game.act(&Act::new("$n drops $p.", who).with(item).hidden(), To::Room);
    if game.world_mut().put(item, Place::Room(room)).is_ok() {
        game.handled(who, item, Handled::Dropped);
    }
}

/// Somebody types `put` and this behind it: `do_put`.
pub fn put(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (what, rest) = first_that_counts(argument);
    let (into, _) = first_that_counts(rest);
    if what.is_empty() {
        return game.tell(who, "Put what in what?\n\r");
    }
    if into.is_empty() {
        return game.tell(who, &[b"Put ", &what[..], b" in what?\n\r"].concat());
    }
    let asked = Asked::read(&what);
    match asked.name() {
        None | Some(b"all") => return game.tell(who, "sorry, you can't do that (yet)\n\r"),
        Some(name) => put_some(game, who, asked, name, &into),
    }
    save(game, who, false);
}

fn put_some(game: &mut impl Scene, who: CharacterId, asked: Asked<'_>, name: &[u8], into: &[u8]) {
    let mut each = Each::of(game.world(), who, asked, Place::Carried(who));
    let mut has_none = true;
    while let Some(item) = each.next(game) {
        has_none = false;
        if let Err(text) = puts(game, who, item, into) {
            return game.tell(who, &text);
        }
    }
    if has_none || each.is_short() {
        game.tell(who, &[b"You don't have the ", name, b".\n\r"].concat());
    }
}

/// They put it there, or read why not.
fn puts(game: &mut impl Scene, who: CharacterId, item: ItemId, into: &[u8]) -> Result<(), Vec<u8>> {
    let because = |text: &str| Err(text.as_bytes().to_vec());
    let world = game.world();
    // It is the wrong way round: only what sticks to a god stays with them. It is for the owner to say
    // whether that is to change.
    if sticks(world, item) && is_a_god(game, who) {
        return because("You can't let go of it, it must be CURSED!\n\r");
    }
    let bag = find::item(game, who, Wanted::read(into), Things::AtHand);
    let Some((bag, is)) = bag.and_then(|bag| Some((bag, world.item(bag)?))) else {
        return Err([b"You don't have the ", into, b".\n\r"].concat());
    };
    if is.kind.known() != Some(ItemKind::Container) {
        let name = is.short_description.as_bytes();
        return Err([name, b" is not a container.\n\r"].concat());
    }
    if is.values[1] & CLOSED != 0 {
        return because("It seems to be closed.\n\r");
    }
    if bag == item {
        return because("You attempt to fold it into itself, but fail.\n\r");
    }
    // Neither what is in the bag nor what the thing weighs by itself counts. That is the owner's to change,
    // too.
    let own = world.item(item).map_or(0, |is| is.weight());
    let inside = world.weight(item).saturating_sub(own);
    if is.weight().saturating_add(inside) >= is.values[0] {
        return because("It won't fit.\n\r");
    }
    let act = |text| Act::new(text, who).with(item).other(Other::Item(bag));
    game.act(&act("You put $p in $P").hidden(), To::Actor);
    if game.world_mut().put(item, Place::Inside(bag)).is_ok() {
        game.act(&act("$n puts $p in $P").hidden(), To::Room);
    }
    Ok(())
}

/// Somebody types `junk` and this behind it: `do_junk`.
pub fn junk(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let what = whole(argument);
    let asked = Asked::of_a_name(what);
    let Some(name) = asked.name().filter(|_| !what.is_empty()) else {
        return game.tell(who, "Junk what?");
    };
    let mut each = Each::of(game.world(), who, asked, Place::Carried(who));
    let (mut count, mut is_stuck) = (0, false);
    while let Some(item) = each.next(game) {
        // To a god, too.
        is_stuck = sticks(game.world(), item);
        if is_stuck {
            break;
        }
        game.world_mut().remove_item(item);
        count += 1;
    }
    if count > 0 {
        let ends = match count {
            1 => " \n\r".to_owned(),
            _ => format!(" ({count}).\n\r"),
        };
        let theirs = Phrase::from("You junk ").words(name).words(ends.as_bytes());
        // Whoever is unseen, also by themselves, does not read it.
        game.act(&Act::new(theirs, who).hidden(), To::Actor);
        let others = Phrase::from("$n junks ").words(name).then(".\n\r");
        game.act(&Act::new(others, who).hidden(), To::Room);
    } else if !is_stuck {
        game.tell(who, "You don't have anything like that\n\r");
    }
    if is_stuck {
        game.tell(who, "You can't let go of it, it must be CURSED!\n\r");
    }
}

/// Somebody types `donate` and this behind it: `do_donate`. It comes to a chest where others get it, and
/// is worth nothing from then on.
pub fn donate(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let what = whole(argument);
    if what.is_empty() {
        return game.tell(who, "What do you wish to donate?\n\r");
    }
    let Some(item) = find::item(game, who, Wanted::read(what), Things::Carried) else {
        return game.tell(who, "You can't donate what you don't have.\n\r");
    };
    if !can_let_go(game, who, item) {
        return game.tell(who, "You can't donate it, it must be CURSED!\n\r");
    }
    let is = game.world().item(item);
    if is.is_none_or(|is| is.cost < 1) {
        return game.tell(who, "Try donating something with a bit of value.\n\r");
    }
    let Some((room, chest)) = chest_for(game.world(), item) else {
        return game.tell(who, "There is no chest for that now.\n\r");
    };
    let act = |text| Act::new(text, who).with(item).hidden();
    let text = "$p materializes thanks to $n's generosity.";
    looking::act_from_afar(game, room, &act(text));
    game.act(&act("$n donates $p."), To::Room);
    game.act(&act("You generously donate $p."), To::Actor);
    let world = game.world_mut();
    let has_come = world.put(item, Place::Inside(chest)).is_ok();
    if let Some(is) = world.item_mut(item).filter(|_| has_come) {
        is.cost = -1;
    }
    save(game, who, false);
}

/// Whoever is in [`DONATIONS`] takes one thing after the other. Whether this command wants all of them, and
/// is answered: `Donation` in spec_rooms.c.
pub fn is_too_much(
    game: &mut impl Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let (first, _) = first_that_counts(argument);
    let is_it = GETS.contains(&command) && first.starts_with(b"all");
    if is_it {
        game.tell(who, "Now now, that would be greedy!\n\r");
    }
    is_it
}

/// Where this one belongs of the chests in [`DONATIONS`], and that room. None if that chest is not there.
fn chest_for(world: &World, item: ItemId) -> Option<(RoomId, ItemId)> {
    let room = world.find_room(DONATIONS)?;
    let words: &[u8] = match world.item(item)?.kind.known() {
        Some(ItemKind::Weapon | ItemKind::Missile | ItemKind::FireWeapon) => b"chest donate weapon",
        Some(ItemKind::Armor) => b"chest donate armor",
        _ => b"chest donate misc",
    };
    let is_it = |chest: &ItemId| {
        let is = world.item(*chest);
        is.is_some_and(|is| is.name.as_bytes() == words)
    };
    let chest = world.items_in(Place::Room(room)).find(is_it)?;
    Some((room, chest))
}

/// Whether it does not stick to them. Nothing sticks to a god.
pub(crate) fn can_let_go(game: &impl Telling, who: CharacterId, item: ItemId) -> bool {
    !sticks(game.world(), item) || is_a_god(game, who)
}

fn sticks(world: &World, item: ItemId) -> bool {
    let is = world.item(item);
    is.is_some_and(|is| is.flags.has(ItemFlags::NODROP))
}

fn is_a_god(game: &impl Telling, who: CharacterId) -> bool {
    let is = game.world().character(who);
    is.is_some_and(|is| is_immortal(is, &game.world().rank(who)))
}

fn short(game: &impl Scene, item: ItemId) -> Vec<u8> {
    let is = game.world().item(item);
    is.map_or(Vec::new(), |is| is.short_description.as_bytes().to_vec())
}
