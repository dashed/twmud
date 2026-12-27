//! `purge` and `chomp`: a god takes away somebody or something, all that is in a room but the players, or
//! whole rooms. `do_purge` in act.wizard.c.

use super::places::is_a_monster;
use super::snoop;
use super::whom::{Purge, right, trust};
use crate::commands::{first_that_counts, whole, without_sign};
use crate::find::{self, People, Things, Wanted};
use crate::leaving::{self, Leaver};
use crate::looking::{self, Eyes};
use crate::movement::come_into;
use crate::player::saving::{IN_THE_GAME, Kept, Saving, keep};
use crate::presence;
use crate::save::InFile;
use crate::session::Name;
use crate::shapes;
use crate::telling::{Act, Attention, Telling, To};
use crate::world::live::{Character, CharacterId, Place, RoomId, World};
use crate::world::number::RoomNumber;
use crate::world::trust::{DEMIGOD, IMPLEMENTOR, SAINT};

/// When a body leaves for good its player has no seat, even with no connection.
pub trait Scene: Saving + Eyes {
    fn leaves_the_auction(&mut self, who: CharacterId);
    fn purged(&mut self, who: CharacterId, player: &Name);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target<T> {
    Monster,
    Shape,
    Player(T),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stays {
    NoSave,
    NotSure(InFile),
}

impl<I> Target<Option<I>> {
    /// Only a player leaving the game needs a receipt. The other two stay distinct even
    /// when they are the bodies of players.
    fn checked<T>(self, save: impl FnOnce(I) -> Result<T, InFile>) -> Result<Target<T>, Stays> {
        match self {
            Self::Monster => Ok(Target::Monster),
            Self::Shape => Ok(Target::Shape),
            Self::Player(None) => Err(Stays::NoSave),
            Self::Player(Some(body)) => save(body).map(Target::Player).map_err(Stays::NotSure),
        }
    }
}

/// What the others read of it is all that is different.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Purge,
    Chomp,
}

const NO: &str = "I'm sorry, Dave.  I can't let you do that.\n\r";

/// `purge`, `purge NAME` and `purge room FIRST [LAST]`. In a shape and in a borrowed monster a god does
/// nothing by it.
pub fn purge(game: &mut impl Scene, who: CharacterId, argument: &[u8], how: How) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let word = whole(argument);
    if word.is_empty() {
        return all_that_is_here(game, who, how);
    }
    let wanted = Wanted::read(word);
    if let Some(other) = find::person(game, who, wanted, People::Here) {
        return somebody(game, who, other, how);
    }
    let floor = game.world().room_of(who).map(Place::Room);
    let found = floor.and_then(|floor| find::item(game, who, wanted, Things::In(floor)));
    if let Some(item) = found {
        let text = match how {
            How::Purge => "$n destroys $p.",
            How::Chomp => "$n chomps $p.  BURP!",
        };
        game.act(&Act::new(text, who).with(item), To::Room);
        game.world_mut().remove_item(item);
        return game.tell(who, "Ok.\n\r");
    }
    let (word, behind) = first_that_counts(argument);
    match word == b"room" {
        true => rooms(game, who, behind),
        false => game.tell(who, "I don't see that here.\n\r"),
    }
}

fn somebody(game: &mut impl Scene, who: CharacterId, other: CharacterId, how: How) {
    let world = game.world();
    let is_player = world.character(other).is_some_and(Character::is_player);
    let may = trust(world, who) >= SAINT && right::<Purge>(world, who, other).is_ok();
    if is_player && !may {
        return game.tell(who, NO);
    }
    let target = if world.is_themselves(other) {
        let has = world.has_theirs(other);
        Target::Player(world.has_a_save(has).then_some(has))
    } else if is_player {
        Target::Shape
    } else {
        Target::Monster
    };
    let ready = target.checked(|body| keep(game, body, IN_THE_GAME));
    let Ok(target) = ready else {
        return game.tell(who, "!!! SAVE FAILED !!! They are still here.\n\r");
    };
    let (theirs, others) = match how {
        How::Purge => (
            "$n disintegrates you! Ahhhh your molecules are ripping apart!",
            "$n disintegrates $N.",
        ),
        How::Chomp => ("$n chomps you!", "$n chomps $N whole!"),
    };
    game.act(&Act::new(theirs, who).towards(other), To::Other);
    game.act(&Act::new(others, who).towards(other), To::Room);
    match target {
        Target::Monster => {
            let _ = leaving::leaves(game, Leaver::Monster(other));
        }
        Target::Shape => shapes::come_back(game, other),
        Target::Player(kept) => {
            let acting = game.world().body_of(other);
            if acting != other && shapes::returns_after_save(game, acting, &kept).is_err() {
                return game.tell(who, NO);
            }
            let Kept { file, account, .. } = kept;
            let linked = game.attention(other) != Attention::Away;
            if linked {
                snoop::is_gone(game, other);
            }
            game.leaves_the_auction(other);
            if linked {
                presence::tells_of_the_link(game, other);
            }
            if leaving::leaves(game, Leaver::Player(other, file)).is_err() {
                return game.tell(who, NO);
            }
            game.purged(other, &account.name);
        }
    }
    if who != other {
        game.tell(who, "Ok.\n\r");
    }
}

/// The room is empty but for the players.
fn all_that_is_here(game: &mut impl Scene, who: CharacterId, how: How) {
    let world = game.world();
    if trust(world, who) < DEMIGOD {
        return;
    }
    let Some(room) = world.room_of(who) else {
        return;
    };
    let text = match how {
        How::Purge => "Thousands of tiny scrubbing bubbles fill the room!\n\r",
        How::Chomp => "$n purges the room.\n\r",
    };
    game.act(&Act::new(text, who), To::Room);
    game.tell_room(room, "The world is cleaner.\n\r", &[]);
    let world = game.world();
    let is_monster = |one: &CharacterId| world.character(*one).is_some_and(|is| !is.is_player());
    let monsters: Vec<_> = world.people(room).filter(is_monster).collect();
    for one in monsters {
        let _ = leaving::leaves(game, Leaver::Monster(one));
    }
    let things: Vec<_> = game.world().items_in(Place::Room(room)).collect();
    for item in things {
        game.world_mut().remove_item(item);
    }
}

/// The rooms with these numbers are gone, and whoever and whatever was there is in the void.
fn rooms(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if trust(game.world(), who) < IMPLEMENTOR {
        return game.tell(who, NO);
    }
    let (first, behind) = first_that_counts(argument);
    let (last, _) = first_that_counts(behind);
    let Some(first) = without_sign(&first) else {
        return game.tell(who, "purge room start [end]\n\r");
    };
    let last = without_sign(&last).unwrap_or(first);
    if first == 0 || last == 0 {
        return game.tell(who, "usage: purge room start [end]\n\r");
    }
    let is_meant =
        |number: RoomNumber| number != RoomNumber::VOID && (first..=last).contains(&number.0);
    let world = game.world();
    let rooms = world.rooms().filter(|(_, room)| is_meant(room.number()));
    let rooms: Vec<_> = rooms.map(|(room, _)| room).collect();
    for room in rooms {
        crumbles(game, room);
    }
    game.tell(who, "Ok.\n\r");
}

/// `purge_one_room`
fn crumbles(game: &mut impl Scene, room: RoomId) {
    let Some(void) = game.world().find_room(RoomNumber::VOID) else {
        return;
    };
    // Leaving removes this person before the Void wakes, even if they
    // cannot enter. Its one reset may put a new monster at the head.
    let first = |world: &World| world.people(room).next();
    while let Some(one) = first(game.world()) {
        let text = "A god strikes the heavens making the ground around you erupt into a\n\r\
                    fluid fountain boiling into the ether.  All that's left is the Void.\n\r";
        game.tell(one, text);
        game.world_mut().leave(one);
        // Whoever cannot go there is nowhere, and their next command brings them to the temple.
        if come_into(game, one, void).is_ok() {
            looking::look(game, one, b"");
            let act = Act::new("$n tumbles into the Void.", one).hidden();
            game.act(&act, To::Room);
        }
        // If a callback ever brings them straight back, keep this room.
        if game.world().room_of(one) == Some(room) {
            return;
        }
    }
    let things: Vec<_> = game.world().items_in(Place::Room(room)).collect();
    for item in things {
        let _ = game.world_mut().put(item, Place::Room(void));
    }
    let gone = game.world_mut().remove_room(room);
    debug_assert!(gone.is_ok(), "nobody and nothing is there any more");
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn only_a_certain_save_lets_a_player_leave() {
        let body: u8 = kani::any();
        let wanted = match kani::any::<u8>() {
            0 => Target::Monster,
            1 => Target::Shape,
            2 => Target::Player(None),
            _ => Target::Player(Some(body)),
        };
        let outcome = match kani::any::<u8>() {
            0 => Err(InFile::Last),
            1 => Err(InFile::This),
            2 => Err(InFile::Unknown),
            _ => Ok(body),
        };
        let mut wrote = None;
        let ready = wanted.checked(|one| {
            assert!(wrote.replace(one).is_none());
            outcome
        });
        match wanted {
            Target::Monster | Target::Shape => {
                assert!(wrote.is_none());
                assert!(matches!(
                    (wanted, ready),
                    (Target::Monster, Ok(Target::Monster)) | (Target::Shape, Ok(Target::Shape))
                ));
            }
            Target::Player(None) => {
                assert!(wrote.is_none() && ready == Err(Stays::NoSave));
            }
            Target::Player(Some(one)) => {
                assert!(wrote == Some(one));
                match outcome {
                    Ok(receipt) => assert!(ready == Ok(Target::Player(receipt))),
                    Err(which) => {
                        kani::cover!(which == InFile::This, "the new file may not last");
                        kani::cover!(which == InFile::Unknown, "neither file could be read");
                        assert!(ready == Err(Stays::NotSure(which)));
                        assert!(wanted.checked(Ok) == Ok(Target::Player(one)));
                    }
                }
            }
        }
    }
}
