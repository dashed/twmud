//! What of somebody's things a save keeps, and an inn takes.

use super::places::places_with;
use super::{CharacterId, ItemId, ItemTraits, Place, World};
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

    /// What a save sees after the shape has handed everything to its owner. The body in the
    /// store may itself have received something since the change of shape.
    pub fn to_write_down(&self, who: CharacterId) -> Vec<Belonging> {
        let kept = self.to_keep(who);
        let own = self.whose(who);
        if own == who {
            kept
        } else {
            let waiting = self.to_keep(own);
            let mut all = Vec::with_capacity(kept.len() + waiting.len());
            handed_on(&kept, own, &waiting, |one| all.push(one));
            all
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

/// What the shape hands over goes at the front of the pack in reverse order,
/// between what the waiting body wears and what it already carries.
fn handed_on(
    kept: &[Belonging],
    to: CharacterId,
    waiting: &[Belonging],
    mut write: impl FnMut(Belonging),
) {
    let mut carried = 0;
    while carried < waiting.len() && !matches!(waiting[carried].at, At::Place(Place::Carried(_))) {
        write(waiting[carried]);
        carried += 1;
    }

    let mut end = kept.len();
    while end != 0 {
        let mut stood = end - 1;
        while stood > 0 && matches!(kept[stood].at, At::Inside(_)) {
            stood -= 1;
        }
        let stands = carried + (kept.len() - end);
        for &one in &kept[stood..end] {
            write(Belonging {
                at: match one.at {
                    At::Place(_) => At::Place(Place::Carried(to)),
                    At::Inside(bag) => inside(bag, stood, stands),
                },
                ..one
            });
        }
        end = stood;
    }

    let stands = carried + kept.len();
    for mut one in waiting[carried..].iter().copied() {
        if let At::Inside(bag) = one.at {
            one.at = inside(bag, carried, stands);
        }
        write(one);
    }
}

/// The list keeps each bag and its contents together, at a new position.
fn inside(bag: usize, before: usize, now: usize) -> At {
    At::Inside((bag - before) + now)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn a_bag_stays_with_its_contents() {
        let (before, now, bag, item): (usize, usize, usize, usize) = kani::any();
        kani::assume(before <= bag && bag < item);
        kani::assume(item - before < usize::MAX - now);
        let after = now + (item - before);
        let holds = after - (item - bag);
        assert!(now <= holds && holds < after);
        assert!(inside(bag, before, now) == At::Inside(holds));
        kani::cover!(now < before && bag != before);
        kani::cover!(now > before && item - bag > 1);
    }

    /// One thing with each body, either worn or carried. A third thing
    /// can go inside either one, or behind the first one with the shape.
    #[kani::proof]
    #[kani::unwind(4)]
    fn a_shape_and_a_waiting_body_share_one_save() {
        let (own, shape) = CharacterId::two_for_proof();
        let (first, second, third) = ItemId::three_for_proof();
        let has = |item, who, worn| Belonging {
            item,
            at: At::Place(if worn {
                Place::Worn(who, Slot::Held)
            } else {
                Place::Carried(who)
            }),
            is_kept: true,
        };
        let held: bool = kani::any();
        let by = has(first, own, held);
        let carried = has(second, shape, kani::any());
        let in_bag = Belonging {
            item: third,
            at: At::Inside(0),
            is_kept: true,
        };
        let where_is: u8 = kani::any();
        let waiting = [by, in_bag];
        let other = if where_is == 1 {
            in_bag
        } else {
            has(third, shape, false)
        };
        let with_shape = [carried, other];
        let own_count = 1 + usize::from(where_is == 0);
        let mut saved = [by; 3];
        let mut written = 0;
        let moving = &with_shape[..3 - own_count];
        handed_on(moving, own, &waiting[..own_count], |one| {
            saved[written] = one;
            written += 1;
        });
        let position = |here: bool| match (held, here) {
            (true, true) => 0,
            (true, false) => 1 + usize::from(where_is == 0),
            (false, true) => 1 + usize::from(where_is != 0),
            (false, false) => 0,
        };
        let own_at = position(true);
        let pack = position(false);
        let from = pack + usize::from(where_is > 1);
        assert!(written == 3);
        assert!(saved[own_at] == by);
        assert!(saved[from] == has(second, own, false));
        if where_is <= 1 {
            let at = if where_is == 0 { own_at } else { from };
            assert!(saved[at + 1].item == third);
            assert!(saved[at + 1].at == At::Inside(at));
            assert!(saved[at + 1].is_kept);
        } else {
            assert!(saved[pack] == has(third, own, false));
        }
        kani::cover!(held && where_is == 1);
        kani::cover!(!held && where_is == 0);
        kani::cover!(!held && where_is > 1);
    }
}
