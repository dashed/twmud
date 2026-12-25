//! The procedures that are compiled in for a kind of monster or item, or for a room: what they begin with,
//! and the commands that they take before the game looks what these do for everybody. A keeper sells, the
//! bank keeps gold, and a board has messages.
//!
//! Those of monsters that are not here yet count as [`Part::SpecialProcedures`] when they begin and in each
//! of their turns. A keeper counts too: in the C++ server they are a warrior besides, who fights like one.
//! Those of rooms and of items that are not here take nothing, and nobody counts that.

use game::boards::{self, BoardNumber};
use game::commands::CommandNumber;
use game::movement::come_into;
use game::telling::{Act, Telling, To};
use game::world::flags::MonsterFlags;
use game::world::live::CharacterId;
use game::world::number::RoomNumber;
use game::{bank, newcomers, presence, shops, socials};

use crate::acting::Owner;
use crate::game::Called;
use crate::missing::Part;
use crate::play::Play;

/// In the first city, and in that of the dwarves.
const BANKS: [RoomNumber; 2] = [RoomNumber(2638), RoomNumber(13521)];
/// Where whoever hunts players begins.
const GUARD_HALL: RoomNumber = RoomNumber(3007);

macro_rules! procedures {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// A procedure that takes commands. Whoever brings one here also tells of it in a story, or
        /// `stories` in conformance fails.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Procedure { $($(#[$doc])* $name),* }

        impl Procedure {
            pub const ALL: &[Procedure] = &[$(Procedure::$name),*];
        }
    };
}

procedures! {
    /// The room is a bank.
    Bank,
    /// The item is a board.
    Board,
    /// The monster has a shop.
    Keeper,
}

impl Procedure {
    /// What this one has.
    fn of(play: &Play<'_>, owner: Owner) -> Option<Procedure> {
        let world = &play.game.world;
        match owner {
            Owner::Room(room) => {
                let is_a_bank = BANKS.contains(&world.room(room)?.number());
                is_a_bank.then_some(Procedure::Bank)
            }
            Owner::Monster(who) => {
                let keeps = has_one(play, who) && shops::kept_by(world, who).is_some();
                keeps.then_some(Procedure::Keeper)
            }
            Owner::Item(item) => {
                BoardNumber::of(world.item(item)?.number()).map(|_| Procedure::Board)
            }
        }
    }
}

/// Somebody has typed a command where this one is. Whether it takes it, and nobody else hears of it:
/// `SPEC_CMD`.
pub fn takes(
    play: &mut Play<'_>,
    owner: Owner,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let Some(procedure) = Procedure::of(play, owner) else {
        return false;
    };
    let takes = match (procedure, owner) {
        (Procedure::Bank, _) => bank::command(play, who, command, argument),
        (Procedure::Keeper, Owner::Monster(keeper)) => {
            shops::command(play, keeper, who, command, argument)
        }
        (Procedure::Board, _) => boards::hears(play, who, command, argument),
        (Procedure::Keeper, Owner::Room(_) | Owner::Item(_)) => false,
    };
    if takes {
        play.game.called.insert(Called::Procedure(procedure));
    }
    takes
}

/// A monster has just been made: `SPEC_INIT`.
pub fn begins(play: &mut Play<'_>, who: CharacterId) {
    if !has_one(play, who) {
        return;
    }
    if shops::kept_by(&play.game.world, who).is_some() {
        shops::opens(&mut play.game.world, who, &mut play.game.random);
    }
    play.is_missing(Part::SpecialProcedures);
}

/// Without this flag a monster has no procedure, whatever its kind has.
fn has_one(play: &Play<'_>, who: CharacterId) -> bool {
    play.has_flag(who, MonsterFlags::SPEC)
}

impl shops::Scene for Play<'_> {
    fn hour(&self) -> u8 {
        self.game.calendar.shows().hour()
    }

    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]) {
        let texts = self.texts();
        socials::act_out(self, &texts.deeds, who, command, argument);
    }

    fn saves(&mut self, who: CharacterId) {
        presence::saves(self, who, false);
    }
}

impl bank::Scene for Play<'_> {
    fn sends_a_hunter(&mut self, level: u8) {
        let Some(kind) = bank::hunter(level) else {
            return;
        };
        let game = &mut *self.game;
        let Some(hall) = game.world.find_room(GUARD_HALL) else {
            return self.game.log(b"No guard hall for bounty hunters");
        };
        let made = newcomers::monster(kind, &mut game.world, &mut game.heart, &mut game.random);
        let Ok(hunter) = made else {
            let text = format!("Problem loading bounty hunter: {kind}");
            return self.game.log(text.as_bytes());
        };
        begins(self, hunter);
        // There is no reason why not: a zone sleeps for players only.
        let _ = come_into(self, hunter, hall);
        self.act(&Act::new("You hear a soft 'pop!'", hunter), To::Room);
        let text = format!("Launching bounty hunter {kind}");
        self.game.log(text.as_bytes());
    }

    fn saves(&mut self, who: CharacterId) {
        presence::saves_here(self, who);
    }
}
