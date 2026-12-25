//! What a day in an inn costs, and what of somebody's things counts there: `add_obj_cost` and the sums
//! of `OfferChar` in recept.c.
//!
//! Every room of an inn asks for nothing today: see [`Rates`]. What counts is the rest: fifty things
//! at most, and what cannot be kept stays in the room. How somebody leaves by one is in
//! [`inn`](crate::inn).

use crate::world::code::{Coded, ItemKind};
use crate::world::flags::ItemFlags;
use crate::world::live::{CharacterId, Item, World};
use crate::world::number::ItemNumber;

/// `MAX_OBJ_SAVE`: whoever has more things that count does not get a room.
pub const MOST_THINGS: usize = 50;

/// What is asked for a day, in percent of the rent that each thing has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rates {
    pub normal: i32,
    /// For [`ItemFlags::RARE`].
    pub limited: i32,
}

impl Rates {
    pub const NOTHING: Rates = Rates {
        normal: 0,
        limited: 0,
    };
    /// Where the corpses of players wait, and what somebody has as they die is priced as there.
    pub const MORGUE: Rates = Rates {
        normal: 30,
        limited: 60,
    };
    /// `RM_MORGUE_HOLDING`
    const HOLDS_THE_DEAD: i32 = 3032;

    /// Those of the room with this number, or of [`IN_THE_GAME`](crate::player::saving::IN_THE_GAME):
    /// `rent_info`.
    pub fn of(room: i32) -> Rates {
        match room {
            Rates::HOLDS_THE_DEAD => Rates::MORGUE,
            _ => Rates::NOTHING,
        }
    }

    /// For this thing alone.
    pub fn price(self, item: &Item) -> i64 {
        let is_limited = item.flags.has(ItemFlags::RARE);
        let percent = if is_limited {
            self.limited
        } else {
            self.normal
        };
        i64::from(item.rent.number()) * i64::from(percent) / 100
    }

    /// For a day, with all that they have.
    pub fn asks(self, world: &World, who: CharacterId) -> i32 {
        offer(world, who, self).rent()
    }
}

/// What a room costs somebody with all that they have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// For a day.
    pub price: i64,
    /// How many of their things count: see [`MOST_THINGS`].
    pub things: usize,
    /// How many are limited.
    pub limited: usize,
}

impl Offer {
    /// The price as a save has it. Fewer things than somebody can have cost as much as that holds.
    pub fn rent(&self) -> i32 {
        i32::try_from(self.price).unwrap_or(i32::MAX)
    }
}

/// What a room with these rates costs them: the sums of `OfferChar`.
pub fn offer(world: &World, who: CharacterId, rates: Rates) -> Offer {
    let mut offer = Offer::default();
    for kept in world.to_keep(who).iter().filter(|kept| kept.is_kept) {
        let Some(item) = world.item(kept.item) else {
            continue;
        };
        offer.price += rates.price(item);
        offer.things += usize::from(counts(item.number(), item.kind));
        offer.limited += usize::from(item.flags.has(ItemFlags::RARE));
    }
    offer
}

/// Whether an inn counts a thing of this kind as one of the fifty that somebody can have:
/// `excluded_item`.
pub(crate) fn counts(number: ItemNumber, kind: Coded<ItemKind>) -> bool {
    use ItemKind::{DrinkContainer, Food, Potion, Scroll};
    let is_used_up = matches!(kind.known(), Some(Food | Potion | DrinkContainer | Scroll));
    // The tokens of a quest and of the trivia, and plants.
    !is_used_up && !matches!(number.0, 22006 | 22051 | 5230..=5244 | 8716..=8749)
}
