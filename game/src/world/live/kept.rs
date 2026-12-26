//! What of somebody's things a save keeps, and an inn takes.

use super::places::places_with;
use super::{Character, CharacterId, ItemId, ItemTraits, Place, World};
use crate::slot::Slot;

/// What an inn asks for a thing and a day, before its [`Rates`](crate::rent::Rates): `cost_per_day`. Below
/// 0 no inn takes it, and no save keeps it.
///
/// Only [`is_kept`](ItemTraits::is_kept) says whether it is below 0:
///
/// ```compile_fail,E0369
/// # let rent = game::world::live::Rent::from(1);
/// let is_kept = rent >= game::world::live::Rent::from(0);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rent(i32);

impl Rent {
    /// Of what nobody can keep.
    pub const NONE: Rent = Rent(-1);

    /// To write it down, and to work out a price.
    pub fn number(self) -> i32 {
        self.0
    }
}

impl From<i32> for Rent {
    fn from(rent: i32) -> Rent {
        Rent(rent)
    }
}

impl ItemTraits {
    /// Whether a save has it. What is in something that is not kept is not kept either.
    pub fn is_kept(&self) -> bool {
        self.rent.0 >= 0
    }
}

/// Something of somebody's, where they have it, and whether a save has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Belonging {
    pub item: ItemId,
    pub at: At,
    pub is_kept: bool,
}

/// Where somebody has a thing that is on a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// In one of the places that the list is about.
    Place(Place),
    /// In the one of this number on the list, from 0. It stands before, and is kept.
    Inside(usize),
}

impl World {
    /// All that they wear, slot by slot, and then what they carry, each followed by what is in it. What
    /// is in something that is not kept is not named.
    pub fn to_keep(&self, who: CharacterId) -> Vec<Belonging> {
        self.kept_of(places_with(who))
    }

    /// The same as a save has it. Whoever is saved in another shape has all of it there as in their own
    /// body once they are back: they wear nothing, and what was the last thing is the first.
    pub fn to_write_down(&self, who: CharacterId) -> Vec<Belonging> {
        let kept = self.to_keep(who);
        if self.character(who).is_some_and(Character::is_shape) {
            handed_on(&kept, who)
        } else {
            kept
        }
    }

    /// As [`World::to_keep`], of what is in this place.
    pub fn kept_in(&self, place: Place) -> Vec<Belonging> {
        self.kept_of([place].into_iter())
    }

    /// What a save does not keep goes to the floor where they are, also out of what it does keep, while
    /// they are still there. Says what that was: `drop_unrented`.
    pub fn leaves_behind(&mut self, who: CharacterId) -> Vec<ItemId> {
        let all = self.kept_of(carried_and_worn(who));
        let left = all.into_iter().filter(|kept| !kept.is_kept);
        self.lets_fall(who, left.map(|kept| kept.item).collect())
    }

    /// As that, but nothing comes out of what they carry or wear: `RemNonRent`.
    pub fn drops_unkept(&mut self, who: CharacterId) -> Vec<ItemId> {
        let all = carried_and_worn(who).flat_map(|place| self.items_in(place));
        let left = all.filter(|item| !self.is_kept(*item));
        self.lets_fall(who, left.collect())
    }

    /// All that they have on them goes to the floor where they are. Whoever is nowhere keeps it.
    pub(crate) fn drops_all(&mut self, who: CharacterId) {
        self.lets_fall(who, self.belongings(who));
    }

    fn lets_fall(&mut self, who: CharacterId, things: Vec<ItemId>) -> Vec<ItemId> {
        let Some(room) = self.room_of(who) else {
            return Vec::new();
        };
        for item in &things {
            let put = self.put(*item, Place::Room(room));
            debug_assert!(put.is_ok(), "the room is there");
        }
        things
    }

    fn is_kept(&self, item: ItemId) -> bool {
        self.item(item).is_some_and(|item| item.is_kept())
    }

    fn kept_of(&self, places: impl Iterator<Item = Place>) -> Vec<Belonging> {
        let listed = self.things.listed(places, |item| item.is_kept());
        let kept = listed.map(|(item, at)| Belonging {
            item,
            at,
            is_kept: self.is_kept(item),
        });
        kept.collect()
    }
}

/// What they carry comes first here, and what they wear slot by slot after it.
fn carried_and_worn(who: CharacterId) -> impl Iterator<Item = Place> {
    let worn = Slot::ALL.map(|slot| Place::Worn(who, slot));
    [Place::Carried(who)].into_iter().chain(worn)
}

/// The last thing comes first, and each is still followed by what is in it. `to` carries them all.
fn handed_on(kept: &[Belonging], to: CharacterId) -> Vec<Belonging> {
    let mut all = Vec::with_capacity(kept.len());
    let mut stood = kept.len();
    let each = kept.chunk_by(|_, next| matches!(next.at, At::Inside(_)));
    for with_all_in_it in each.rev() {
        stood -= with_all_in_it.len();
        let stands = all.len();
        all.extend(with_all_in_it.iter().map(|one| Belonging {
            at: match one.at {
                At::Place(_) => At::Place(Place::Carried(to)),
                At::Inside(bag) => At::Inside(bag - stood + stands),
            },
            ..*one
        }));
    }
    all
}
