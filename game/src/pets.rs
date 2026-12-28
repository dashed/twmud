//! Whoever buys a pet: `SPECIAL(pet_shops)` in spec_rooms.c. The animals wait in the room behind the shop,
//! which no exit leads to, and whoever pays gets a new one of the same kind.
//!
//! It obeys for good, and is as wild as others of its kind: no spell has tamed it.

use crate::behind::room_behind;
use crate::commands::{first_that_counts, whole};
use crate::find::{Wanted, unseen};
use crate::following::{self, has_place};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{Character, CharacterId, World};
use crate::world::number::{MonsterNumber, RoomNumber};
use crate::world::template::KindRef;
use crate::zones::Sweeps;

/// Where they are: one has animals, and in the other one mercenaries wait for work.
pub const PET_SHOPS: [RoomNumber; 2] = [RoomNumber(2631), RoomNumber(13530)];

/// So many monsters can follow whoever buys one more.
const MOST: usize = 3;

/// The words that mean a pet, with those that its owner gives it, are shorter: whoever hates or fears it has
/// them in a `char_list`.
const NAME_AND_END: usize = 50;

/// One that can be bought.
struct Pet {
    kind: KindRef<MonsterNumber>,
    price: i64,
}

/// None for whoever plays: they are no pet in another shape either.
fn for_sale(is: &Character) -> Option<Pet> {
    if is.is_player() {
        return None;
    }
    Some(Pet {
        kind: is.monster_entry()?,
        price: is.life().experience().saturating_mul(6),
    })
}

pub(crate) fn lists(scene: &mut impl Stage, who: CharacterId) {
    scene.tell(who, "Available pets are:\n\r");
    let world = scene.world();
    let there = room_behind(world, who).into_iter();
    let there = there.flat_map(|room| world.people(room));
    let line = |pet| {
        let is = world.character(pet)?;
        let price = for_sale(is)?.price;
        let name = is.about().short_description.as_bytes();
        (price > 0).then(|| [format!("{price:12} - ").as_bytes(), name, b"\n\r"].concat())
    };
    let lines: Vec<_> = there.filter_map(line).collect();
    for line in lines {
        scene.tell(who, &line);
    }
}

pub(crate) fn sells(scene: &mut (impl Making + Sweeps), who: CharacterId, argument: &[u8]) {
    let (word, rest) = first_that_counts(argument);
    let its_name = whole(rest);
    if !has_place(scene, who) {
        return;
    }
    let world = scene.world();
    if monsters_with(world, who) >= MOST {
        let text = "Sorry, but SPCA rules forbid ownership of more than three pets.\n\r";
        return scene.tell(who, text);
    }
    let there = room_behind(world, who);
    let found = there.and_then(|room| unseen::person_in(world, room, Wanted::read(&word)));
    let found = found.and_then(|pet| world.character(pet));
    let Some((is, pet)) = found.and_then(|is| Some((is, for_sale(is)?))) else {
        return scene.tell(who, "There is no such pet!\n\r");
    };
    if !its_name.is_empty() && is.name().len() + 1 + its_name.len() >= NAME_AND_END {
        return scene.tell(who, "There is no room for that name on the sign.\n\r");
    }
    let (hand, town) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
    let price = u32::try_from(pet.price).ok();
    let paid = price.map(|price| scene.world_mut().pay(hand, town, price));
    if !matches!(paid, Some(Ok(()))) {
        return scene.tell(who, "You don't have enough gold!\n\r");
    }
    // Copy the kind waiting behind the shop, even when its number is repeated.
    if let Ok(new) = newcomers::monster(pet.kind, &mut scene.parts()) {
        belongs(scene, new, who, its_name);
    }
}

fn monsters_with(world: &World, leader: CharacterId) -> usize {
    let is_player = |who| world.character(who).is_some_and(Character::is_player);
    world
        .followers(leader)
        .filter(|who| !is_player(*who))
        .count()
}

/// Nobody learns anything from the end of a pet.
fn belongs(
    scene: &mut (impl Stage + Sweeps),
    pet: CharacterId,
    owner: CharacterId,
    its_name: &[u8],
) {
    let world = scene.world_mut();
    world.has_no_experience(pet);
    if !its_name.is_empty() {
        has_a_sign(world, pet, its_name);
    }
    if let Some(room) = world.room_of(owner) {
        // A zone where somebody buys something is awake.
        let _ = come_into(scene, pet, room);
    }
    // It has just come, and nobody follows it.
    let _ = following::is_sold(scene, pet, owner);
    scene.tell(owner, "May you enjoy your pet.\n\r");
    let bought = Act::new("$n bought $N as a pet.", owner).towards(pet);
    scene.act(&bought, To::Room);
}

/// This word means it, too, and whoever looks at it reads it.
fn has_a_sign(world: &mut World, pet: CharacterId, its_name: &[u8]) {
    let words = world.name_of(pet).unwrap_or_default();
    let words = [words, b" ", its_name].concat();
    world.name_monster(pet, words.into());
    if let Some(about) = world.about_mut(pet) {
        let sign: &[u8] = b"A small sign on a chain around the neck says 'My Name is ";
        let looks = about.description();
        about.description = Some([looks, sign, its_name, b"'\n\r"].concat().into());
    }
}
