//! `purge` and `chomp`: a god takes away somebody or something, all that is in a room but the players, or
//! whole rooms. `do_purge` in act.wizard.c.

use super::places::is_a_monster;
use super::whom::{Purge, right, trust};
use crate::commands::{first_that_counts, whole, without_sign};
use crate::find::{self, People, Things, Wanted};
use crate::gods::admission::Doorkeeping;
use crate::leaving::{self, Leaver};
use crate::looking;
use crate::movement::come_into;
use crate::player::saving::{IN_THE_GAME, Kept, keep};
use crate::presence::Scene;
use crate::shapes;
use crate::telling::{Act, Telling, To};
use crate::world::live::{Character, CharacterId, Place, RoomId};
use crate::world::number::RoomNumber;
use crate::world::trust::{DEMIGOD, IMPLEMENTOR, SAINT};

/// What the others read of it is all that is different.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Purge,
    Chomp,
}

const NO: &str = "I'm sorry, Dave.  I can't let you do that.\n\r";

/// `purge`, `purge NAME` and `purge room FIRST [LAST]`. In a shape and in a borrowed monster a god does
/// nothing by it.
pub fn purge(game: &mut (impl Scene + Doorkeeping), who: CharacterId, argument: &[u8], how: How) {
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

fn somebody(game: &mut (impl Scene + Doorkeeping), who: CharacterId, other: CharacterId, how: How) {
    let world = game.world();
    let is_player = world.character(other).is_some_and(Character::is_player);
    let may = trust(world, who) >= SAINT && right::<Purge>(world, who, other).is_ok();
    if is_player && !may {
        return game.tell(who, NO);
    }
    let (theirs, others) = match how {
        How::Purge => (
            "$n disintegrates you! Ahhhh your molecules are ripping apart!",
            "$n disintegrates $N.",
        ),
        How::Chomp => ("$n chomps you!", "$n chomps $N whole!"),
    };
    game.act(&Act::new(theirs, who).towards(other), To::Other);
    game.act(&Act::new(others, who).towards(other), To::Room);
    ends(game, other);
    // Nobody reads it who meant themselves.
    game.tell(who, "Ok.\n\r");
}

/// A monster is gone with all that it has. A player in another body comes back out of it. If it was their
/// own body that was meant, they are saved with all that they have and leave the game, and nobody plays them
/// any more: `purge_char`.
fn ends(game: &mut (impl Scene + Doorkeeping), who: CharacterId) {
    let world = game.world();
    if !world.character(who).is_some_and(Character::is_player) {
        // Whoever is dead already leaves with their death.
        let _ = leaving::leaves(game, Leaver::Monster(who));
        return;
    }
    let (own, acting) = (world.who_is(who), world.body_of(who));
    if acting != own {
        let now = game.now();
        shapes::come_back(game, acting, now);
    }
    if own != who {
        return;
    }
    // Without a link hardly anybody sees them. That is not for their next login.
    let seen = game.world().unseen_below(own);
    game.turns_out(own, b"");
    game.world_mut().hides_below(own, seen);
    // If there is no save, what they have would be lost: they stay, without a link.
    // What `find` says of them stays as it was, as with the dead.
    if let Ok(Kept { file, account, .. }) = keep(game, own, IN_THE_GAME)
        && leaving::leaves(game, Leaver::Player(own, file)).is_ok()
    {
        game.has_left(account);
    }
}

/// The room is empty but for the players.
fn all_that_is_here(game: &mut (impl Scene + Doorkeeping), who: CharacterId, how: How) {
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
        ends(game, one);
    }
    let things: Vec<_> = game.world().items_in(Place::Room(room)).collect();
    for item in things {
        game.world_mut().remove_item(item);
    }
}

/// The rooms with these numbers are gone, and whoever and whatever was there is in the void.
fn rooms(game: &mut (impl Scene + Doorkeeping), who: CharacterId, argument: &[u8]) {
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
    let people: Vec<_> = game.world().people(room).collect();
    for one in people {
        let text = "A god strikes the heavens making the ground around you erupt into a\n\r\
                    fluid fountain boiling into the ether.  All that's left is the Void.\n\r";
        game.tell(one, text);
        game.world_mut().leave(one);
        // Whoever cannot go there is nowhere, and their next command brings them to the temple.
        let _ = come_into(game, one, void);
        looking::look(game, one, b"");
        let act = Act::new("$n tumbles into the Void.", one).hidden();
        game.act(&act, To::Room);
    }
    let things: Vec<_> = game.world().items_in(Place::Room(room)).collect();
    for item in things {
        let _ = game.world_mut().put(item, Place::Room(void));
    }
    let gone = game.world_mut().remove_room(room);
    debug_assert!(gone.is_ok(), "nobody and nothing is there any more");
}
