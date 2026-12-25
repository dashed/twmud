//! What of somebody's things a save keeps. A thing has its rent from its file, and one with a rent
//! below 0 cannot be left with a receptionist.

use super::{CharacterId, ItemId, ItemTraits, Place, World};
use crate::slot::Slot;

impl ItemTraits {
    /// Whether a save has it. What is in something that is not kept is not kept either.
    pub fn is_kept(&self) -> bool {
        self.rent >= 0
    }
}

/// Something of somebody's, and whether a save has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub item: ItemId,
    pub is_kept: bool,
}

impl World {
    /// All that they wear, slot by slot, and then what they carry, each followed by what is in it. What
    /// is in something that is not kept is not named.
    pub fn to_keep(&self, who: CharacterId) -> Vec<Kept> {
        self.kept_of(self.belongings(who))
    }

    /// What a save does not keep goes to the floor where they are, also out of what it does keep, while
    /// they are still there. Says what that was: `drop_unrented`.
    pub fn leaves_behind(&mut self, who: CharacterId) -> Vec<ItemId> {
        let all = self.kept_of(self.carried_and_worn(who));
        let left = all.into_iter().filter(|kept| !kept.is_kept);
        self.lets_fall(who, left.map(|kept| kept.item).collect())
    }

    /// As that, but nothing comes out of what they carry or wear: `RemNonRent`.
    pub fn drops_unkept(&mut self, who: CharacterId) -> Vec<ItemId> {
        let mut all = self.carried_and_worn(who);
        all.retain(|item| !self.item(*item).is_some_and(|item| item.is_kept()));
        self.lets_fall(who, all)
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

    /// What they carry comes first here, and what they wear slot by slot after it.
    fn carried_and_worn(&self, who: CharacterId) -> Vec<ItemId> {
        let mut all: Vec<_> = self.items_in(Place::Carried(who)).collect();
        let worn = Slot::ALL.iter().filter_map(|slot| self.worn(who, *slot));
        all.extend(worn);
        all
    }

    /// This goes no deeper itself: a damaged save can have 30,000 bags, each in the one before.
    fn kept_of(&self, first: Vec<ItemId>) -> Vec<Kept> {
        let mut all = Vec::new();
        // The next one is the last.
        let mut left = first;
        left.reverse();
        while let Some(item) = left.pop() {
            let is_kept = self.item(item).is_some_and(|item| item.is_kept());
            all.push(Kept { item, is_kept });
            if is_kept {
                let at = left.len();
                left.extend(self.items_in(Place::Inside(item)));
                left[at..].reverse();
            }
        }
        all
    }
}
