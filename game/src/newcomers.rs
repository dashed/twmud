//! New monsters and items: `make_mobile` and `make_object`. Whoever wants one, for a zone, a
//! program, a shop or a god, asks here, and it comes with all that it needs.
//!
//! A monster is nowhere yet, and an item comes to a place at once. What a special procedure does at
//! the start (`SPEC_INIT`) is left to the caller.

use crate::effects::EffectId;
use crate::pulse::Heart;
use crate::random::Random;
use crate::sounds::{self, Sounding, Source};
use crate::world::live::{CannotPut, CharacterId, Item, ItemId, Missing, Place, World};
use crate::world::making;
use crate::world::number::{ItemNumber, MonsterNumber};

pub fn monster<T: From<Sounding>>(
    number: MonsterNumber,
    world: &mut World,
    heart: &mut Heart<T>,
    random: &mut impl Random,
) -> Result<CharacterId, Missing> {
    let who = world.new_monster(number, heart.now(), random)?;
    let source = Source::Monster(who);
    let first = sounds::first(source.pulses(world), heart, random);
    sounds::wait(source, first, heart);
    Ok(who)
}

/// Somebody comes back into the game from their save: what wears off with the time begins to do so,
/// and what they own is heard.
///
/// The server draws for the first sound of each thing as it makes it, and here all are made before. That
/// is another order only in the first pulse of an hour, and only if something of theirs makes sounds.
pub fn player<T>(who: CharacterId, world: &World, heart: &mut Heart<T>, random: &mut impl Random)
where
    T: From<Sounding> + From<(CharacterId, EffectId)>,
{
    let effects = world.character(who).map(|is| is.causes().effects());
    let effects = effects.into_iter().flat_map(|effects| effects.list());
    for (id, effect) in effects.rev() {
        heart.in_pulses(effect.due().pulses(), (who, *id).into());
    }
    for item in world.belongings(who) {
        for item in world.with_all_inside(item) {
            let pulses = world.item(item).and_then(sounds::of_item);
            let first = sounds::first(pulses, heart, random);
            sounds::wait(Source::Item(item), first, heart);
        }
    }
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
pub fn item<T: From<Sounding>>(
    number: ItemNumber,
    place: Place,
    world: &mut World,
    heart: &mut Heart<T>,
    random: &mut impl Random,
) -> Result<ItemId, CannotMake> {
    item_somewhere(number, |_, _| Some(place), world, heart, random)
}

/// The same for one whose place is looked for only when it is made.
pub fn item_somewhere<T: From<Sounding>, R: Random>(
    number: ItemNumber,
    place: impl FnOnce(&World, &mut R) -> Option<Place>,
    world: &mut World,
    heart: &mut Heart<T>,
    random: &mut R,
) -> Result<ItemId, CannotMake> {
    let rolled = roll(number, world, heart, random).map_err(CannotMake::Missing)?;
    let place = place(world, random).ok_or(CannotMake::NoPlace)?;
    let added = world.add_item(rolled.item, place);
    let id = added.map_err(CannotMake::Put)?;
    sounds::wait(Source::Item(id), rolled.first_sound, heart);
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
