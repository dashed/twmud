//! What is gone after some hours: corpses and parts of them, scraps, and what the gods gave back.
//!
//! Each has a timer, which goes off every hour until it is over: `corpse_timer` and
//! `pc_corpse_timer` in fight.c, `scraps_timer` in scrap.c and `reimb_timer` in act.wizard.c. The
//! hours that are left are the item's own [`hours`](crate::world::live::Item::hours), which a save
//! has too. Whoever carries or wears it makes them fewer as well: [`crate::recovery`]. After a login
//! they do so alone, and it is never over: the server starts no timer for what comes out of a save.

use crate::pulse::Heart;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{ItemId, Perishing, Place, World};
use crate::world::number::RoomNumber;

/// `RM_MORGUE_HOLDING`
const MORGUE: RoomNumber = RoomNumber(3032);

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

/// The timer of something that will be gone. Only [`begin`] makes one, and one for each at most:
///
/// ```compile_fail,E0451
/// use game::{decay::{Decaying, How}, world::live::Perishing};
/// fn another(what: Perishing) -> Decaying {
///     Decaying { what, how: How::Rots }
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Decaying {
    what: Perishing,
    how: How,
}

impl Decaying {
    pub fn item(&self) -> ItemId {
        self.what.item()
    }

    pub fn how(&self) -> How {
        self.how
    }
}

/// From now on it has so many hours left, and is gone after them. False, and nothing changes, if it
/// perishes already or is not there.
#[must_use]
pub fn begin<T: From<Decaying>>(
    item: ItemId,
    how: How,
    hours: i32,
    world: &mut World,
    heart: &mut Heart<T>,
) -> bool {
    let Some(what) = world.perishes_in(item, hours) else {
        return false;
    };
    heart.in_pulses(0, Decaying { what, how }.into());
    true
}

/// Its timer has gone off. It is asked for again here, if there is still something left.
pub fn due<T: From<Decaying>>(timer: Decaying, game: &mut impl Stage, heart: &mut Heart<T>) {
    let (item, how) = (timer.item(), timer.how);
    // The original counts what the gods gave twice in each hour.
    let hours = if how == How::Fades { 2 } else { 1 };
    let Some(left) = game.world_mut().lets_perish(&timer.what, hours) else {
        return;
    };
    // It means to say so an hour before, and does in the last one.
    if how == How::Fades && left == 0 {
        say(game, item, "$p begins to fade.", "$p begins to fade.");
    }
    if left > 0 {
        heart.in_pulses(0, timer.into());
        return;
    }
    let (in_your_hands, there) = match how {
        How::Rots | How::RotsAsPlayer => ("$p dissolves.", "$p dissolves."),
        How::FallsApart => ("$p falls apart in your hands.", "$p falls apart."),
        How::Fades => ("$p fades away in your hands.", "$p fades away."),
    };
    say(game, item, in_your_hands, there);
    ends(game.world_mut(), item, how);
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
        Some(Place::Inside(_)) | None => {}
    }
}

/// `ObjFromCorpse`: what was in it stays. Of what somebody wore the server would end itself here;
/// nothing that perishes can be worn and have something in it.
fn ends(world: &mut World, item: ItemId, how: How) {
    let place = world.place(item);
    let to = match place {
        Some(Place::Carried(who) | Place::Worn(who, _)) => world.room_of(who).map(Place::Room),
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
