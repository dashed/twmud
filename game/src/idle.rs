//! Who is away from their keyboard. Whoever types nothing for hours of the game is taken to a room of its
//! own, the void, and learns a little there: `check_idling` in comm.c. What they type next brings them
//! back into the talk of others, but not to the room where they were. Only a new connection does that.

use crate::channels::log::the_file_has;
use std::collections::BTreeMap;

use crate::fight;
use crate::movement::come_into;
use crate::player::saving::save;
use crate::presence;
use crate::telling::{Act, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, World};
use crate::world::number::RoomNumber;

const LIMBO: RoomNumber = RoomNumber(1);
/// The rooms of the pirates, and where whoever is still there goes when they have left.
const SHIPS: std::ops::RangeInclusive<i64> = 525..=530;
const TEMPLE: RoomNumber = RoomNumber(3005);

/// From where they were taken to the void: `was_in_room`.
/// A new connection can bring them back. Their next line clears it.
#[derive(Debug, Default)]
pub struct Absent(BTreeMap<CharacterId, RoomNumber>);

impl Absent {
    pub fn forgets_the_gone(&mut self, world: &World) {
        self.0.retain(|who, _| world.character(*who).is_some());
    }
}

pub trait Scene: presence::Scene {
    fn absent(&mut self) -> &mut Absent;
    fn pirates_are_here(&self) -> bool;
    /// If they write on a board, that ends:
    /// [`Sessions::leaves_the_board`](crate::session::Sessions::leaves_the_board).
    fn leaves_the_board(&mut self, who: CharacterId);
}

/// Somebody plays and has typed a line, whatever it is for.
pub fn types(game: &mut impl Scene, who: CharacterId) {
    game.world_mut().clear_idle(who);
    if game.absent().0.remove(&who).is_some() {
        let act = Act::new("$n has returned.", who).hidden();
        game.act(&act, To::Room);
    }
}

/// Somebody controls the body again, from a new connection, and is where they were before the void.
pub fn is_back(game: &mut impl Scene, who: CharacterId) {
    game.world_mut().clear_idle(who);
    if let Some(number) = game.absent().0.get(&who).copied() {
        goes_to(game, who, number);
    }
}

/// char_to_room resolves even a familiar number anew, falling back to the Void.
fn goes_to(game: &mut impl Scene, who: CharacterId, number: RoomNumber) {
    if let Some(room) = game.world().find_room_or_void(number) {
        let _ = come_into(game, who, room);
    }
}

/// An hour of the game has gone by for a player who is no god.
pub fn hour(game: &mut impl Scene, who: CharacterId) {
    let is_at_sea = number_of_room(game.world(), who).is_some_and(|room| SHIPS.contains(&room.0));
    if is_at_sea && !game.pirates_are_here() {
        the_file_has(
            game,
            "Sending character back to temple square from pirate quest.",
        );
        goes_to(game, who, TEMPLE);
        game.tell(
            who,
            "The pirate quest is now over.  You are sent back to town.\n\r",
        );
    }
    let stored = number_of_room(game.world(), who) == Some(RoomNumber::STORAGE);
    if !game.world_mut().starts_idle_hour(who, stored) {
        return;
    }
    if !game.world().has_chosen(who, PlayerFlags::AFK) {
        goes_away(game, who);
    }
    let room = number_of_room(game.world(), who);
    if let Some(room) = room
        && let std::collections::btree_map::Entry::Vacant(entry) = game.absent().0.entry(who)
    {
        entry.insert(room);
        goes_to_the_void(game, who);
    }
    if game.world_mut().finishes_idle_hour(who) {
        game.world_mut().learns_by_waiting(who);
    }
}

fn number_of_room(world: &World, who: CharacterId) -> Option<RoomNumber> {
    let room = world.room_of(who).and_then(|room| world.room(room))?;
    Some(room.number())
}

fn goes_to_the_void(game: &mut impl Scene, who: CharacterId) {
    if let Some(other) = game.world().opponent(who) {
        fight::stop(game, other);
        fight::stop(game, who);
    }
    save(game, who, false);
    let act = Act::new("$n disappears into the void.", who).hidden();
    game.act(&act, To::Room);
    game.tell(who, "You have been idle, and are pulled into a void.\n\r");
    game.tell(
        who,
        "After being afk for 30 minutes, you will earn 1200 xp per tick.\n\r",
    );
    game.leaves_the_board(who);
    goes_to(game, who, LIMBO);
}

/// Somebody goes away from their keyboard, or is back: `do_afk`.
pub fn goes_away(game: &mut impl Scene, who: CharacterId) {
    let world = game.world_mut();
    let is_away = !world.has_chosen(who, PlayerFlags::AFK);
    world.choose(who, PlayerFlags::AFK, is_away);
    let (own, others) = match is_away {
        true => ("You are now AFK.\n\r", "$n steps away from the keyboard."),
        false => (
            "You return to the keyboard.\n\r",
            "$n returns to the keyboard.",
        ),
    };
    game.tell(who, own);
    let rank = game.world().rank(who);
    let Some(room) = game.world().room_of(who) else {
        return;
    };
    let people: Vec<CharacterId> = game.world().people(room).collect();
    for one in people {
        let may_know = !rank.stealthy || game.world().rank(one).trust >= rank.unseen_below;
        if one != who && may_know {
            game.act(&Act::new(others, who).towards(one), To::Other);
        }
    }
}
