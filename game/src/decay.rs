//! What is gone after some hours: corpses and parts of them, scraps, and what the gods gave back.
//!
//! Each has a timer, which goes off every hour until it is over: `corpse_timer` and
//! `pc_corpse_timer` in fight.c, `scraps_timer` in scrap.c and `reimb_timer` in act.wizard.c. The
//! hours that are left are the item's own [`hours`](crate::world::live::Item::hours), which a save
//! has too. Whoever carries or wears it makes them fewer as well: [`crate::recovery`]. After a login
//! they do so alone, and it is never over: the server starts no timer for what comes out of a save.

use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{HoursLeft, ItemId, MORGUE, Perishing, Place, World};

pub use crate::world::live::HowItPerishes as How;

/// How the item came to have a timer. A copy keeps the original's way of perishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Item(How),
    Copy(How),
    Head,
    BodyPart,
}

impl From<How> for Origin {
    fn from(how: How) -> Self {
        Self::Item(how)
    }
}

impl Origin {
    pub fn how(self) -> How {
        match self {
            Self::Item(how) | Self::Copy(how) => how,
            Self::Head | Self::BodyPart => How::Rots,
        }
    }

    fn tag(self, name: &[u8]) -> Vec<u8> {
        let start = match self {
            Self::Item(How::Rots) => "corpse ",
            Self::Item(How::RotsAsPlayer) => "pc corpse ",
            Self::Item(How::FallsApart) => "scraps ",
            Self::Item(How::Fades) => "reimb ",
            Self::Copy(_) => "copy of ",
            Self::Head => "head ",
            Self::BodyPart => "body part ",
        };
        // The mask can only see the first 255 bytes. scrap.c keeps at most 199.
        let room = if self == Self::Item(How::FallsApart) {
            199
        } else {
            255
        };
        let name = &name[..name.len().min(room - start.len())];
        [start.as_bytes(), name].concat()
    }
}

/// The timer of something that will be gone. Only [`begin`] makes one, and one for each at most:
///
/// ```compile_fail,E0451
/// use game::{decay::Decaying, world::live::Perishing};
/// fn another(what: Perishing) -> Decaying {
///     Decaying { what, tag: Vec::new() }
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Decaying {
    what: Perishing,
    tag: Vec<u8>,
}

impl Decaying {
    pub(crate) fn tag(&self) -> &[u8] {
        &self.tag
    }

    pub fn item(&self) -> ItemId {
        self.what.item()
    }
}

/// From now on it has so many hours left, and is gone after them. False, and nothing changes, if it
/// perishes already or is not there.
#[must_use]
pub fn begin(item: ItemId, origin: impl Into<Origin>, hours: i32, world: &mut World) -> bool {
    let origin = origin.into();
    let Some(what) = world.perishes_in(item, origin.how(), hours) else {
        return false;
    };
    let name = world
        .item(item)
        .map_or(&b""[..], |item| item.name.as_bytes());
    let tag = origin.tag(name);
    world.waits(0, Decaying { what, tag });
    true
}

/// What this needs besides telling and the world.
pub trait Fading: Stage {
    /// If this item is for sale, close the sale and remove the item with it.
    /// See [`vanishes`](crate::auction::vanishes).
    #[must_use]
    fn removed_from_sale(&mut self, item: ItemId) -> bool;
}

/// Its timer has gone off. If there is still something left it waits for another hour.
pub fn due(timer: Decaying, game: &mut impl Fading) {
    let item = timer.item();
    let Some(how) = game.world().item(item).and_then(|item| item.perishes()) else {
        return;
    };
    match game.world_mut().lets_perish(&timer.what) {
        None => return,
        Some(HoursLeft::Nothing) => {}
        Some(left) => {
            if left == HoursLeft::LastHour {
                say(game, item, "$p begins to fade.", "$p begins to fade.");
            }
            return game.world_mut().waits(0, timer);
        }
    }
    let (in_your_hands, there) = match how {
        How::Rots | How::RotsAsPlayer => ("$p dissolves.", "$p dissolves."),
        How::FallsApart => ("$p falls apart in your hands.", "$p falls apart."),
        How::Fades => ("$p fades away in your hands.", "$p fades away."),
    };
    say(game, item, in_your_hands, there);
    if !game.removed_from_sale(item) {
        ends(game.world_mut(), item, how);
    }
}

/// Whoever has it reads the one, and everybody in the room where it lies the other.
fn say(game: &mut impl Stage, item: ItemId, in_your_hands: &'static str, there: &'static str) {
    match game.world().place(item) {
        Some(Place::Carried(who) | Place::Worn(who, _)) => {
            game.act(&Act::new(in_your_hands, who).with(item), To::Actor);
        }
        Some(Place::Room(room)) => {
            // As if the first one in the room did it: who does not see them reads nothing.
            let first = game.world().people(room).next();
            if let Some(first) = first {
                let act = Act::new(there, first).with(item).hidden();
                game.act(&act, To::Room);
                game.act(&act, To::Actor);
            }
        }
        Some(Place::Inside(_) | Place::Lot(_)) | None => {}
    }
}

/// A corpse is gone, and what was in it is where that was.
pub(crate) fn leaves_what_is_inside(world: &mut World, corpse: ItemId) {
    ends(world, corpse, How::Rots);
}

/// `ObjFromCorpse`: what was in it stays. Of what somebody wore the server would end itself here;
/// nothing that perishes can be worn and have something in it.
fn ends(world: &mut World, item: ItemId, how: How) {
    let place = world.place(item);
    let to = match place {
        Some(Place::Carried(who) | Place::Worn(who, _)) => world.room_of(who).map(Place::Room),
        // Nobody has what is in it, and nobody gets it.
        Some(Place::Lot(_)) => None,
        other => other,
    };
    let number = |place| match place {
        Some(Place::Room(room)) => world.room(room).map(|room| room.number()),
        _ => None,
    };
    let all_goes = how == How::RotsAsPlayer && number(place) == Some(MORGUE);
    if let Some(to) = to.filter(|_| !all_goes) {
        let inside: Vec<_> = world.items_in(Place::Inside(item)).collect();
        for one in inside {
            let put = world.put(one, to);
            debug_assert!(put.is_ok(), "it was in something that is there");
        }
    }
    world.remove_item(item);
}
