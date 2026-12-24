//! New monsters and items: `make_mobile` and `make_object`. Whoever wants one, for a zone, a
//! program, a shop or a god, asks here, and it comes with all that it needs.
//!
//! They are nowhere yet. What a special procedure does at the start (`SPEC_INIT`) is left to the
//! caller.

use crate::pulse::Heart;
use crate::random::Random;
use crate::sounds::{self, Sounding, Source};
use crate::world::live::{CharacterId, Counting, ItemId, Missing, World};
use crate::world::making;
use crate::world::number::{ItemNumber, MonsterNumber};

pub fn monster<T: From<Sounding>>(
    number: MonsterNumber,
    world: &mut World,
    heart: &mut Heart<T>,
    random: &mut impl Random,
) -> Result<CharacterId, Missing> {
    let who = world.new_monster(number, random)?;
    sounds::begin(Source::Monster(who), world, heart, random);
    Ok(who)
}

/// One that differs a little from others of its kind: `make_object` without `NORAND`.
pub fn item<T: From<Sounding>>(
    number: ItemNumber,
    world: &mut World,
    heart: &mut Heart<T>,
    random: &mut impl Random,
) -> Result<ItemId, Missing> {
    let kind = world.item_kinds().find(number).ok_or(Missing::Unknown)?;
    let item = making::varied_item(kind, random);
    let id = world.enter_item(item, Counting::Changes);
    sounds::begin(Source::Item(id), world, heart, random);
    Ok(id)
}
