//! For how many hours something is still there: `timer` of an item in the server, and `corpse_timer`,
//! which says whether it perishes by itself.
//!
//! An item has this number once. A save keeps it, wear makes it smaller while somebody has the item on
//! them, and so does each hour of something that perishes. Only here is it written:
//!
//! | What | Who |
//! |---|---|
//! | [`World::perishes_in`] | [`decay::begin`](crate::decay::begin), for whoever makes a corpse or scraps |
//! | [`World::lets_perish`] | [`decay::due`](crate::decay::due), each hour |
//! | [`World::wears`] | [`recovery`](crate::recovery), each hour that somebody has it |
//! | [`Item::has_hours`] | a login, before the item is in the world |
//!
//! Whatever comes out of a save does not perish by itself any more, however many hours it has left.

use super::{Item, ItemId, World};

/// What it does as its hours pass, and then: [`crate::decay`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum How {
    /// The corpse of a monster, or a part of anybody.
    Rots,
    /// The corpse of a player. In the morgue all that is in it goes with it, too.
    RotsAsPlayer,
    /// The scraps of what was broken.
    FallsApart,
    /// What a god gave to somebody who had lost their things.
    Fades,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Hours {
    left: i32,
    /// None if it does not perish by itself.
    perishes: Option<How>,
}

impl Hours {
    /// False, and nothing changes, if it perishes already.
    fn begin(&mut self, how: How, hours: i32) -> bool {
        if self.perishes.is_some() {
            return false;
        }
        *self = Hours {
            left: hours,
            perishes: Some(how),
        };
        true
    }

    /// The server's number goes round below its smallest, too.
    fn pass(&mut self, hours: i32) -> i32 {
        self.left = self.left.wrapping_sub(hours);
        self.left
    }

    /// What has none left has none to lose.
    fn wear(&mut self, by: Wear) {
        if self.left > 0 {
            self.left -= by as i32;
        }
    }

    /// Whatever comes into the world does not perish yet, nor does the copy of something that does.
    pub(super) fn come(&mut self) {
        self.perishes = None;
    }
}

/// How much an hour with somebody takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    /// They carry it, or something in which it is.
    Carried = 1,
    /// They wear it, or something in which it is.
    Worn = 2,
}

/// Something perishes. There is one of these for each item that does, so nothing perishes twice as
/// fast: only the world makes them, and nobody can copy one.
///
/// ```compile_fail,E0451
/// use game::world::live::{ItemId, Perishing};
/// fn another(item: ItemId) -> Perishing {
///     Perishing { item }
/// }
/// ```
/// ```compile_fail,E0308
/// use game::world::live::Perishing;
/// fn another(one: &Perishing) -> Perishing {
///     one.clone()
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the item stays for ever if nobody lets its hours pass"]
pub struct Perishing {
    item: ItemId,
}

impl Perishing {
    pub fn item(&self) -> ItemId {
        self.item
    }
}

impl Item {
    /// So many hours are left, for what perishes or once did. It may be any number.
    pub fn hours(&self) -> i32 {
        self.hours.left
    }

    /// None if it stays for as long as nobody takes it away.
    pub fn perishes(&self) -> Option<How> {
        self.hours.perishes
    }

    /// For whoever has an item from a save, and has not given it to the world. Nobody else can say how
    /// many hours it has:
    ///
    /// ```compile_fail,E0599
    /// use game::world::live::{ItemId, World};
    /// fn forever(world: &mut World, item: ItemId) {
    ///     world.item_mut(item).unwrap().has_hours(i32::MAX);
    /// }
    /// ```
    pub fn has_hours(&mut self, hours: i32) {
        self.hours.left = hours;
    }
}

impl World {
    /// From now on the item perishes, and has so many hours left. None, and nothing changes, if it
    /// does so already or is gone.
    pub fn perishes_in(&mut self, item: ItemId, how: How, hours: i32) -> Option<Perishing> {
        let begins = self.things.get_mut(item)?.hours.begin(how, hours);
        begins.then_some(Perishing { item })
    }

    /// Hours pass for something that perishes. How many are left: with none or less it is over, and
    /// whoever asks takes it out of the world. None if it is gone already.
    pub fn lets_perish(&mut self, what: &Perishing, hours: i32) -> Option<i32> {
        Some(self.things.get_mut(what.item)?.hours.pass(hours))
    }

    /// An hour in which somebody has the item on them. Whether it perishes does not matter.
    pub fn wears(&mut self, item: ItemId, by: Wear) {
        if let Some(item) = self.things.get_mut(item) {
            item.hours.wear(by);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn any() -> Hours {
        Hours {
            left: kani::any(),
            perishes: kani::any::<bool>().then(any_how),
        }
    }

    fn any_how() -> How {
        let all = [How::Rots, How::RotsAsPlayer, How::FallsApart, How::Fades];
        all[kani::any_where::<usize, _>(|place| *place < all.len())]
    }

    /// So nothing that perishes is there for ever: each hour that is not the last leaves fewer.
    #[kani::proof]
    fn every_hour_brings_the_end_closer() {
        let mut hours = any();
        let (before, by) = (hours.left, kani::any_where(|by: &i32| (1..=2).contains(by)));
        kani::assume(before >= i32::MIN + by);
        let left = hours.pass(by);
        kani::cover!(left == 0, "the last hour");
        assert!(left <= 0 || left < before);
        assert!(left == hours.left);
    }

    #[kani::proof]
    fn nothing_begins_to_perish_twice() {
        let mut hours = any();
        let (before, how, now) = (hours, any_how(), kani::any());
        let begins = hours.begin(how, now);
        kani::cover!(begins, "it begins");
        kani::cover!(!begins, "it perishes already");
        if begins {
            assert!(before.perishes.is_none() && hours.perishes == Some(how) && hours.left == now);
        } else {
            assert!(before.perishes.is_some() && hours == before);
        }
        let begun = hours;
        assert!(!hours.begin(any_how(), kani::any()) && hours == begun);
    }

    /// Wear takes what there is and at most one hour more, and nothing overflows.
    #[kani::proof]
    fn wear_only_takes() {
        let mut hours = any();
        let before = hours;
        hours.wear(if kani::any() {
            Wear::Worn
        } else {
            Wear::Carried
        });
        kani::cover!(hours.left == -1, "worn in its last hour");
        assert!(hours.perishes == before.perishes);
        assert!(hours.left <= before.left);
        assert!(hours.left == before.left || hours.left >= -1);
    }
}
