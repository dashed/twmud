//! All that somebody means by `sword`, `3*sword`, `all.sword` or `all`, one thing after the other.
//!
//! Whatever is done to one of them can change where the others are, or whoever does it: a trap goes off, a
//! program takes something away or makes something new. So the next one is only looked for when it is asked
//! for. What is handed out is where it was meant, and whoever means it can reach it, at that moment.

use super::{Asked, Things, Wanted, item};
use crate::sight::View;
use crate::world::live::{CharacterId, ItemId, Place, World};

#[derive(Debug)]
pub struct Each<'a> {
    who: CharacterId,
    place: Place,
    next: Next<'a>,
}

#[derive(Debug)]
enum Next<'a> {
    /// What was there in the beginning, seen or not, as far as nobody has asked for it.
    OfAll(std::vec::IntoIter<ItemId>),
    /// The first one that they see and that has this name, so many times more.
    Named {
        wanted: Wanted<'a>,
        times: usize,
        has_number: bool,
        /// Some commands leave everything in place. They go on from the last one.
        kept: Option<std::vec::IntoIter<ItemId>>,
    },
}

impl<'a> Each<'a> {
    /// What `who` means of all that is in this place.
    ///
    /// Of `all.sword` there are at most as many as there are things in the beginning. The C++ server looks
    /// for the next one until there is none, and would never end if a program always made another one.
    pub fn of(world: &World, who: CharacterId, asked: Asked<'a>, place: Place) -> Each<'a> {
        let there = world.items_in(place);
        let named = |wanted, times, has_number| Next::Named {
            wanted,
            times,
            has_number,
            kept: None,
        };
        let next = match asked {
            Asked::Everything => Next::OfAll(there.collect::<Vec<_>>().into_iter()),
            Asked::Every(wanted) => named(wanted, there.count(), false),
            Asked::Some(count, wanted) => named(wanted, count.into(), true),
            Asked::One(wanted) => named(wanted, 1, true),
        };
        Each { who, place, next }
    }

    /// The same for what they carry and keep. Two of the second cap are the second and the fourth.
    pub(crate) fn kept(world: &World, who: CharacterId, word: &'a [u8]) -> Each<'a> {
        let place = Place::Carried(who);
        let mut each = Each::of(world, who, Asked::of_a_name(word), place);
        if let Next::Named { kept, .. } = &mut each.next {
            *kept = Some(world.items_in(place).collect::<Vec<_>>().into_iter());
        }
        each
    }

    /// None when there are no more, or when `who` cannot reach the place any longer.
    pub fn next(&mut self, view: &impl View) -> Option<ItemId> {
        let world = view.world();
        if !can_reach(world, self.who, self.place) {
            return None;
        }
        match &mut self.next {
            Next::OfAll(all) => all.find(|item| world.place(*item) == Some(self.place)),
            Next::Named {
                wanted,
                times,
                kept,
                ..
            } => {
                let left = times.checked_sub(1)?;
                let (who, place) = (self.who, self.place);
                let found = match kept {
                    None => item(view, who, *wanted, Things::In(place)),
                    Some(there) => wanted.among(there.by_ref(), |id| {
                        world.place(id) == Some(place)
                            && super::means_item(view, who, wanted.name(), id)
                    }),
                }?;
                *times = left;
                Some(found)
            }
        }
    }

    /// Whether they wanted a number of them, and have not got so many.
    pub fn is_short(&self) -> bool {
        matches!(
            self.next,
            Next::Named {
                times: 1..,
                has_number: true,
                ..
            }
        )
    }
}

/// What is in the room that somebody is in, on the floor or in something, or with them.
fn can_reach(world: &World, who: CharacterId, place: Place) -> bool {
    let around = match place {
        Place::Room(room) => Some(room),
        Place::Inside(holder) => world.room_around(holder),
        Place::Carried(one) | Place::Worn(one, _) => return one == who,
        Place::Lot(_) => None,
    };
    around.is_some() && around == world.room_of(who)
}
