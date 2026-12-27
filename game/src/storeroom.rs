//! The one storeroom in spec_rooms.c. The shipped game has no strms folder and
//! never makes one. Whatever lies on the floor stays for this game only.

use crate::carrying;
use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, DROP, GET};
use crate::telling::Telling;
use crate::world::live::{CharacterId, Place};
use crate::world::number::RoomNumber;

pub const ROOM: RoomNumber = RoomNumber(363);

/// The first command here tries to open the store, only once in the life of the game.
#[derive(Default)]
pub struct Storeroom {
    tried: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Other,
    Refuse,
    List,
    Deposit,
    Withdraw,
}

/// What that command asks of this room. It can pass the command on.
#[must_use]
pub struct Visit {
    first: bool,
    action: Action,
}

impl Storeroom {
    pub fn hears(&mut self, command: CommandNumber) -> Visit {
        let first = command.0 != 0 && !std::mem::replace(&mut self.tried, true);
        let action = match command {
            GET | DROP => Action::Refuse,
            crate::shops::LIST => Action::List,
            CommandNumber(crate::bank::DEPOSIT) => Action::Deposit,
            CommandNumber(crate::bank::WITHDRAW) => Action::Withdraw,
            _ => Action::Other,
        };
        Visit { first, action }
    }
}

impl Visit {
    /// An ordinary transfer can run the programs of a thing. Look up the room
    /// again after the transfer, also if the person could take or give nothing.
    pub fn answers(
        self,
        game: &mut impl carrying::Scene,
        who: CharacterId,
        argument: &[u8],
    ) -> bool {
        if self.first {
            // The first read fails, the attempt to make the file reports that it
            // could not open it, then the second read reports the same.
            cannot_open(game, who);
            cannot_open(game, who);
        }
        match self.action {
            Action::Other => return false,
            Action::Refuse => game.tell(
                who,
                "You cannot do that here, use withdraw or deposit instead\n\r",
            ),
            Action::List => lists(game, who),
            Action::Deposit => {
                // semguard: -commands-through-interpret -- the interpreter allowed deposit, which hands the thing over by dropping it
                carrying::drop_things(game, who, argument);
                cannot_open(game, who);
            }
            Action::Withdraw => {
                // semguard: -commands-through-interpret -- the interpreter allowed withdraw, which has them pick the thing up
                carrying::get(game, who, argument);
                cannot_open(game, who);
            }
        }
        true
    }
}

fn cannot_open(game: &mut impl carrying::Scene, who: CharacterId) {
    let world = game.world();
    let text = match world.room_of(who).and_then(|id| world.room(id)) {
        Some(room) => format!(
            "Couldn't open storeroom file strms/{}.storeroom",
            room.number()
        ),
        None => "This can't happen, -1 has a storeroom but doesn't exist!".to_owned(),
    };
    all_gods_read(game, &text);
}

fn lists(game: &mut impl carrying::Scene, who: CharacterId) {
    game.tell(who, "Your clan keep is storing the following items:\n\r");
    game.tell(who, "----------------------------------------------\n\r");
    let Some(here) = game.world().room_of(who) else {
        return game.tell(who, "Error in saveroom\n\r");
    };
    // This list names everything on the floor, once each, in room order.
    let items = game.world().items_in(Place::Room(here)).collect::<Vec<_>>();
    for item in items {
        if let Some(thing) = game.world().item(item) {
            let line = [thing.short_description.as_bytes(), b"\n\r"].concat();
            game.tell(who, &line);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The two command numbers vary independently, including an idle callback.
    #[kani::proof]
    fn only_the_first_command_tries_to_open() {
        let mut room = Storeroom::default();
        let a: u16 = kani::any();
        let b: u16 = kani::any();
        let first = room.hears(CommandNumber(a));
        let next = room.hears(CommandNumber(b));
        assert_eq!(first.first, a != 0);
        assert_eq!(next.first, a == 0 && b != 0);
        assert_eq!(room.tried, a != 0 || b != 0);
        assert_eq!(
            next.action,
            match b {
                10 | 60 => Action::Refuse,
                59 => Action::List,
                219 => Action::Deposit,
                220 => Action::Withdraw,
                _ => Action::Other,
            }
        );
        kani::cover!(
            a == 0 && next.first && next.action == Action::Withdraw,
            "the first real command"
        );
        kani::cover!(
            a == 15 && !next.first && next.action == Action::Deposit,
            "somebody looked before"
        );
        kani::cover!(b == 10 && next.action == Action::Refuse, "a refusal");
        kani::cover!(b == 59 && next.action == Action::List, "the list");
        kani::cover!(
            b == 167 && next.action == Action::Other,
            "a different command"
        );
    }
}
