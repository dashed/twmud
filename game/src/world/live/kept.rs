//! What of somebody's things a save keeps. A thing has its rent from its file, and one with a rent
//! below 0 cannot be left with a receptionist.

use super::{CharacterId, Item, ItemId, Place, World};

impl Item {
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

    /// What a save does not keep goes to the floor where they are, while they are still there. Says what
    /// that was: `drop_unrented`.
    pub fn leaves_behind(&mut self, who: CharacterId) -> Vec<ItemId> {
        let Some(room) = self.room_of(who) else {
            return Vec::new();
        };
        let carried = self.items_in(Place::Carried(who)).collect();
        let mut all = self.kept_of(carried);
        let carries = |item: &ItemId| self.place(*item) == Some(Place::Carried(who));
        let worn = self.belongings(who).into_iter();
        all.extend(self.kept_of(worn.filter(|item| !carries(item)).collect()));
        let left = all.into_iter().filter(|kept| !kept.is_kept);
        let left: Vec<_> = left.map(|kept| kept.item).collect();
        for item in &left {
            let put = self.put(*item, Place::Room(room));
            debug_assert!(put.is_ok(), "the room is there, and has room for all");
        }
        left
    }

    /// This goes no deeper itself: a damaged save can have 30,000 bags, each in the one before.
    fn kept_of(&self, first: Vec<ItemId>) -> Vec<Kept> {
        let mut all = Vec::new();
        // The next one is the last.
        let mut left = first;
        left.reverse();
        while let Some(item) = left.pop() {
            let is_kept = self.item(item).is_some_and(Item::is_kept);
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
