//! An item in a save, and in the game.

use crate::newcomers::{self, Parts};
use crate::random::Random;
use crate::save::record::{Item as Saved, ItemEffect};
use crate::save::{Items, LongText, Save};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::{ItemFlags, WearFlags};
use crate::world::live::{CharacterId, Item, ItemId, Weight, World};
use crate::world::making;
use crate::world::number::ItemNumber;
use crate::world::template::{Effect, ItemTemplate, with_the_place_of_a_light};
use crate::world::text::Text;

pub(super) fn number(saved: &Saved) -> ItemNumber {
    match saved.number {
        Saved::OF_NO_KIND => ItemNumber::NONE,
        number => ItemNumber(number.into()),
    }
}

/// The numbers of all items in a save.
pub fn numbers(items: &Items) -> impl Iterator<Item = ItemNumber> {
    items.iter().map(|(_, _, item)| number(item))
}

/// `object_from_data` first tries the numbered kind. Even without one the item comes back.
/// The second notice names the player whose item it is.
/// At startup a saved corpse and its contents have no such owner.
pub(crate) fn unpack(
    saved: &Saved,
    parts: &mut Parts<'_, impl Random>,
    who: Option<CharacterId>,
    notices: &mut Vec<Vec<u8>>,
) -> Item {
    let name = who.and_then(|who| parts.world.name_of(who));
    let kind = read_kind(parts.world, saved, name, notices);
    from_save(saved, kind, parts.random)
}

/// What the gods read when the server looks at all the equipment of somebody away. No item
/// enters the game, and no dice are rolled for it.
pub fn equipment_notices(world: &World, save: &Save) -> Vec<Vec<u8>> {
    let name = save.character.names.name.as_bytes();
    let mut notices = Vec::new();
    for (_, _, saved) in save.items.iter() {
        read_kind(world, saved, Some(name), &mut notices);
    }
    notices
}

pub(super) fn read_kind<'a>(
    world: &'a World,
    saved: &Saved,
    name: Option<&[u8]>,
    notices: &mut Vec<Vec<u8>>,
) -> Option<&'a ItemTemplate> {
    let number = number(saved);
    let kind = world.item_kinds().find(number);
    if kind.is_none() {
        if number != ItemNumber::NONE {
            notices.push(newcomers::missing_kind(number).into_bytes());
        }
        if let Some(name) = name {
            notices.push(super::reading_notice(&[
                name,
                b": Made ",
                saved.name.as_bytes(),
                b" from whole cloth!",
            ]));
        }
    }
    kind
}

/// The item of a save as it is in the game: `object_from_data` in db.player.c.
///
/// It is as the save has it, but for the place of what burns. Its price and what can be read on it come
/// from its kind.
fn from_save(saved: &Saved, kind: Option<&ItemTemplate>, random: &mut impl Random) -> Item {
    filled_in(saved, making::saved_item(number(saved), kind, random))
}

/// The same for a look at the save of somebody who is away: nothing is drawn for it, and it has nothing
/// that only its kind says.
pub(super) fn to_look_at(saved: &Saved) -> Item {
    filled_in(saved, making::of_no_kind(number(saved)))
}

fn filled_in(saved: &Saved, mut item: Item) -> Item {
    let text = |text: &LongText| Text::from(text.as_bytes());
    item.name = text(&saved.name);
    item.short_description = text(&saved.short_description);
    item.description = Some(text(&saved.description));
    item.action_description = text(&saved.action_description);
    item.kind = Coded::from_number(saved.kind);
    item.flags = ItemFlags(saved.flags.into());
    item.values = saved.values;
    item.wear = with_the_place_of_a_light(WearFlags(saved.wear), item.kind, item.values);
    // A container for drinks weighs what its kind does without anything in it. In an old save it can be
    // heavier, by all that has ever been filled into it.
    let is_known = matches!(item.weight, Weight::Empty(_));
    if !is_known || item.kind.known() != Some(ItemKind::DrinkContainer) {
        item.weight = saved.weight.into();
    }
    item.rent = saved.rent.into();
    item.level = saved.level.into();
    item.durability = saved.durability.into();
    item.encumbrance = saved.encumbrance.into();
    item.effects = saved.effects.each_ref().map(|effect| Effect {
        on: effect.applies_to,
        by: effect.modifier.into(),
    });
    item.no_loot = saved.no_loot;
    item.has_hours(saved.timer);
    item
}

/// What a save can hold of an item, and how many bytes of its texts it cannot. Where the game has
/// 64 bits for a number and the save 32, the others are lost: `putobject`. None if it is gone.
pub fn to_save(world: &World, id: ItemId) -> Option<(Saved, usize)> {
    Some(written(world.item(id)?, world.values_as_saved(id)?))
}

fn written(item: &Item, values: [i32; 4]) -> (Saved, usize) {
    let mut lost = 0;
    let mut text = |text: &Text| {
        let (kept, more) = LongText::cut(text.as_bytes());
        lost += more;
        kept
    };
    let saved = Saved {
        // The world has none above 40001.
        number: item.number().0 as u16,
        kind: item.kind.number(),
        wear: item.wear.0,
        values,
        flags: item.flags.0 as u32,
        weight: item.weight(),
        timer: item.hours(),
        rent: item.rent.number(),
        level: item.level as i32,
        durability: item.durability as i32,
        encumbrance: item.encumbrance as i32,
        no_loot: item.no_loot,
        name: text(&item.name),
        short_description: text(&item.short_description),
        description: item.description.as_ref().map(&mut text).unwrap_or_default(),
        action_description: text(&item.action_description),
        effects: item.effects.map(|effect| ItemEffect {
            applies_to: effect.on,
            modifier: effect.by as i32,
        }),
    };
    (saved, lost)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::world::code::Code;

    /// Whatever numbers a file can have.
    fn any_saved() -> Saved {
        Saved {
            number: kani::any(),
            kind: kani::any(),
            wear: kani::any(),
            values: kani::any(),
            flags: kani::any(),
            weight: kani::any(),
            timer: kani::any(),
            rent: kani::any(),
            level: kani::any(),
            durability: kani::any(),
            encumbrance: kani::any(),
            no_loot: kani::any(),
            name: LongText::default(),
            short_description: LongText::default(),
            description: LongText::default(),
            action_description: LongText::default(),
            effects: [(); 5].map(|()| ItemEffect {
                applies_to: kani::any(),
                modifier: kani::any(),
            }),
        }
    }

    /// Of a kind that is in no file any more: nothing is drawn for it.
    struct Nothing;

    impl Random for Nothing {
        fn number(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("nothing is drawn")
        }

        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("nothing is drawn")
        }
    }

    #[kani::proof]
    fn no_number_is_cut() {
        let before = any_saved();
        let item = from_save(&before, None, &mut Nothing);
        assert!(item.description.is_some());
        let (after, lost) = written(&item, item.values);
        let is_light = before.kind == ItemKind::Light.number() && before.values[2] != 0;
        kani::cover!(
            is_light && after.wear != before.wear,
            "a light has its place now"
        );
        kani::cover!(!is_light, "anything else");
        kani::cover!(before.number == Saved::OF_NO_KIND, "of no kind");
        assert!(lost == 0);
        let light = if is_light { WearFlags::WEAR_LIGHT.0 } else { 0 };
        let wear = before.wear | light;
        assert!(after == Saved { wear, ..before });
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_number_that_is_cut_is_noticed() {
        let before = any_saved();
        let mut item = from_save(&before, None, &mut Nothing);
        kani::cover!(before.level == 40_000, "more than 16 bits have");
        item.level = i64::from(item.level as i16);
        assert!(written(&item, item.values).0.level == before.level);
    }
}
