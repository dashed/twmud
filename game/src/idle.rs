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

/// So many hours nothing happens.
const PATIENCE: i32 = 8;
/// From then on an hour counts twice, and whoever has more than these learns.
const LONG: i32 = 27;
const VOID: RoomNumber = RoomNumber(1);
/// The rooms of the pirates, and where whoever is still there goes when they have left.
const SHIPS: std::ops::RangeInclusive<i64> = 525..=530;
const TEMPLE: RoomNumber = RoomNumber(3005);

#[derive(Clone, Copy, Debug, Default)]
struct Idle {
    /// Since they typed something: `specials.timer`. A god can say another number, also one below 0.
    hours: i32,
    /// From where they were taken to the void: `was_in_room`. They have not typed since.
    was_in: Option<RoomNumber>,
}

/// Those who have typed nothing in this hour.
#[derive(Debug, Default)]
pub struct Absent(BTreeMap<CharacterId, Idle>);

impl Absent {
    /// Whoever is gone is not idle.
    pub fn forgets_the_gone(&mut self, world: &World) {
        self.0.retain(|who, _| world.character(*who).is_some());
    }

    /// Hours of the game for which they have typed nothing.
    pub fn hours(&self, who: CharacterId) -> i32 {
        self.0.get(&who).map_or(0, |idle| idle.hours)
    }

    /// A god says for how many: `@set timer`.
    pub(crate) fn is_idle_for(&mut self, who: CharacterId, hours: i32) {
        self.0.entry(who).or_default().hours = hours;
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
    let idle = game.absent().0.remove(&who);
    if idle.is_some_and(|idle| idle.was_in.is_some()) {
        let act = Act::new("$n has returned.", who).hidden();
        game.act(&act, To::Room);
    }
}

/// Somebody controls the body again, from a new connection, and is where they were before the void.
pub fn is_back(game: &mut impl Scene, who: CharacterId) {
    let Some(idle) = game.absent().0.get_mut(&who) else {
        return;
    };
    idle.hours = 0;
    // The old number may now lead to a new room, or to the Void.
    if let Some(number) = idle.was_in
        && let Some(room) = game.world().find_room_or_void(number)
    {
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
        if let Some(temple) = game.world().find_room(TEMPLE) {
            let _ = come_into(game, who, temple);
        }
        game.tell(
            who,
            "The pirate quest is now over.  You are sent back to town.\n\r",
        );
    }
    let idle = game.absent().0.entry(who).or_default();
    idle.hours += 1;
    // Whoever is in another shape waits in the store, and is not idle.
    if idle.hours <= PATIENCE || number_of_room(game.world(), who) == Some(RoomNumber::STORAGE) {
        return;
    }
    if !game.world().has_chosen(who, PlayerFlags::AFK) {
        goes_away(game, who);
    }
    let room = number_of_room(game.world(), who);
    let idle = game.absent().0.entry(who).or_default();
    if let (None, Some(room)) = (idle.was_in, room) {
        idle.was_in = Some(room);
        goes_to_the_void(game, who);
    }
    let idle = game.absent().0.entry(who).or_default();
    idle.hours += 1;
    if idle.hours > LONG {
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
    if let Some(void) = game.world().find_room(VOID) {
        let _ = come_into(game, who, void);
    }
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
