//! New monsters and items: `make_mobile` and `make_object`. Whoever wants one, for a zone, a
//! program, a shop or a god, asks here, and it comes with all that it needs.
//!
//! A monster is nowhere yet, and an item comes to a place at once.

use crate::decay;
use crate::monsters::procedures;
use crate::pulse::Heart;
use crate::random::Random;
use crate::shops;
use crate::sounds::{self, Source};
use crate::world::flags::MonsterFlags;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CannotPut, CharacterId, Item, ItemId, Missing, Place, World};
use crate::world::making;
use crate::world::number::{ItemNumber, MonsterNumber};

/// Whoever gives somebody something new.
pub trait Gives {
    /// A new one of this kind comes to somebody, as [`item`] makes it. None if there is no such kind.
    fn gets_new(&mut self, who: CharacterId, kind: ItemNumber) -> Option<ItemId>;
}

pub fn monster<T>(
    number: MonsterNumber,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Result<CharacterId, Missing> {
    let who = world.new_monster(number, heart.now(), random)?;
    let source = Source::Monster(who);
    let first = sounds::first(source.pulses(world), heart, random);
    sounds::wait(source, first, world);
    let is = world.character(who);
    if is.is_some_and(|is| is.traits().flags.has(MonsterFlags::SPEC)) {
        opens(who, world, heart, random);
        procedures::start(world, who);
    }
    Ok(who)
}

/// A keeper has one of each thing that their shop always has, and its gold: `init_shop_keeper`. Nobody
/// else gets anything.
pub fn opens<T>(
    keeper: CharacterId,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut impl Random,
) {
    let Some(shop) = shops::kept_by(world, keeper) else {
        return;
    };
    let (sells, gold) = (shop.sells, shop.gold.max(0).unsigned_abs());
    for number in sells {
        // Some shops have less than five such things.
        let _ = item(number, Place::Carried(keeper), world, heart, random);
    }
    let (hand, new) = (Purse::Hand(keeper), Purse::Outside(Outside::New));
    let has = world.gold_in(hand).unwrap_or_default() as u32;
    let paid = world.pay(hand, new, has);
    let paid = paid.and_then(|()| world.pay(new, hand, gold));
    debug_assert_eq!(paid, Ok(()), "a purse has room for what a file can say");
}

/// Somebody has come back into the game from their save, with all that they own: it is heard.
///
/// The server draws for the first sound of each thing as it makes it, and here all are made before. That
/// is another order only in the first pulse of an hour, and only if something of theirs makes sounds.
pub fn player<T>(who: CharacterId, world: &mut World, heart: &Heart<T>, random: &mut impl Random) {
    for item in world.belongings(who) {
        for item in world.with_all_inside(item) {
            is_heard(item, world, heart, random);
        }
    }
}

/// An item comes back into the world as it was written down in a letter.
pub fn known_item<T>(
    item: Item,
    place: Place,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Result<ItemId, CannotPut> {
    let id = world.add_item(item, place)?;
    is_heard(id, world, heart, random);
    Ok(id)
}

/// From now on, if it makes sounds.
fn is_heard<T>(item: ItemId, world: &mut World, heart: &Heart<T>, random: &mut impl Random) {
    let pulses = world.item(item).and_then(sounds::of_item);
    let first = sounds::first(pulses, heart, random);
    sounds::wait(Source::Item(item), first, world);
}

/// Why there is no new item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotMake {
    /// No file describes such an item.
    Missing(Missing),
    /// It cannot come to its place.
    Put(CannotPut),
    /// There is no place for it.
    NoPlace,
}

/// One that differs a little from others of its kind, and comes to this place: `make_object`
/// without `NORAND`.
pub fn item<T>(
    number: ItemNumber,
    place: Place,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Result<ItemId, CannotMake> {
    item_somewhere(number, |_, _| Some(place), world, heart, random)
}

/// The same for one whose place is looked for only when it is made.
pub fn item_somewhere<T, R: Random>(
    number: ItemNumber,
    place: impl FnOnce(&World, &mut R) -> Option<Place>,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut R,
) -> Result<ItemId, CannotMake> {
    let rolled = roll(number, world, heart, random).map_err(CannotMake::Missing)?;
    let place = place(world, random).ok_or(CannotMake::NoPlace)?;
    let added = world.add_item(rolled.item, place);
    let id = added.map_err(CannotMake::Put)?;
    sounds::wait(Source::Item(id), rolled.first_sound, world);
    Ok(id)
}

/// Another one like this, which comes to this place: `copy_object`, for the spell `clone`. What it has of
/// this one is for [`making::copy_of`] to say. A pile has as many coins as this one, and nobody pays for
/// them. If this one rots or fades away, so does the other, in as many hours.
pub fn copy<T>(
    of: ItemId,
    place: Place,
    world: &mut World,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Result<ItemId, CannotPut> {
    let copy = making::copy_of(world, of, random).ok_or(CannotPut::Gone)?;
    let first_sound = sounds::first(sounds::of_item(&copy), heart, random);
    let id = world.add_item(copy, place)?;
    sounds::wait(Source::Item(id), first_sound, world);
    if let Some(coins) = world.gold_in(Purse::Pile(of)) {
        let new = Purse::Outside(Outside::New);
        let paid = world.pay(new, Purse::Pile(id), coins as u32);
        debug_assert_eq!(paid, Ok(()), "a new pile has room for what another one has");
    }
    let lasts = world.item(of).map(|of| (of.perishes(), of.hours()));
    if let Some((Some(how), hours)) = lasts {
        let begins = decay::begin(id, how, hours, world);
        debug_assert!(begins, "nothing new perishes yet");
    }
    Ok(id)
}

/// Luck decides about an item that nobody gets: the server makes some before it looks where they
/// go, and throws them away.
pub fn item_for_nobody<T>(
    number: ItemNumber,
    world: &World,
    heart: &Heart<T>,
    random: &mut impl Random,
) {
    // Nothing is made of a kind that there is not.
    let _ = roll(number, world, heart, random);
}

/// All that luck has to say about a new item.
struct Rolled {
    item: Item,
    first_sound: Option<i32>,
}

fn roll<T>(
    number: ItemNumber,
    world: &World,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Result<Rolled, Missing> {
    let kind = world.item_kinds().find(number).ok_or(Missing::Unknown)?;
    let item = making::varied_item(kind, random);
    let first_sound = sounds::first(sounds::of_item(&item), heart, random);
    Ok(Rolled { item, first_sound })
}
