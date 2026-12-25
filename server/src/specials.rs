//! The procedures that are compiled in for a kind of monster or item, or for a room, as far as they take
//! commands before the game looks what these do for everybody. A keeper sells, the bank keeps gold, a board
//! has messages, and nobody gets all that is donated at once.
//!
//! Those of monsters that are not here yet count as `Part::SpecialProcedures` in each of their turns. Those
//! of rooms and of items that are not here take nothing, and nobody counts that.

use game::boards::{self, BoardNumber};
use game::commands::CommandNumber;
use game::movement::come_into;
use game::telling::{Act, Telling, To};
use game::world::flags::MonsterFlags;
use game::world::live::{CharacterId, ItemId, Place};
use game::world::number::{ItemNumber, RoomNumber};
use game::{bank, carrying, clans, guilds, newcomers, presence, shops, socials};

use crate::acting::Owner;
use crate::game::Called;
use crate::play::Play;

/// In the first city, and in that of the dwarves.
const BANKS: [RoomNumber; 2] = [RoomNumber(2638), RoomNumber(13521)];
/// The altars of the clans, and the shops that give a thing other words.
const ALTARS: [RoomNumber; 2] = [RoomNumber(10620), RoomNumber(10657)];
const RENAMERS: [RoomNumber; 5] = [
    RoomNumber(3195),
    RoomNumber(10421),
    RoomNumber(10517),
    RoomNumber(10621),
    RoomNumber(10656),
];
const FORGER: RoomNumber = RoomNumber(9);
/// That of the guilds.
const VAULT: RoomNumber = RoomNumber(2637);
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
    /// The room has the altar of a clan.
    Altar,
    /// The room is a bank.
    Bank,
    /// The item is a board.
    Board,
    /// The room has the chests for what somebody donates.
    Chests,
    /// Here somebody makes one weapon of two.
    Forger,
    /// The room is the bank of the guilds.
    GuildBank,
    /// The monster has a shop.
    Keeper,
    /// Here somebody gives a thing other words.
    Renamer,
}

impl Procedure {
    /// What this one has.
    fn of<P>(play: &Play<'_, P>, owner: Owner) -> Option<Procedure> {
        let world = &play.game.world;
        match owner {
            Owner::Room(room) => {
                let number = world.room(room)?.number();
                let all = [
                    (Procedure::Altar, &ALTARS[..]),
                    (Procedure::Bank, &BANKS),
                    (Procedure::Chests, &[carrying::DONATIONS]),
                    (Procedure::Forger, &[FORGER]),
                    (Procedure::GuildBank, &[VAULT]),
                    (Procedure::Renamer, &RENAMERS),
                ];
                let is_here = |(_, rooms): &(_, &[RoomNumber])| rooms.contains(&number);
                all.into_iter()
                    .find(is_here)
                    .map(|(procedure, _)| procedure)
            }
            Owner::Character(who) => {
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
pub fn takes<P>(
    play: &mut Play<'_, P>,
    owner: Owner,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let Some(procedure) = Procedure::of(play, owner) else {
        return false;
    };
    let takes = match (procedure, owner) {
        (Procedure::Altar, _) => clans::altar(play, who, command, argument),
        (Procedure::Bank, _) => bank::command(play, who, command, argument),
        (Procedure::Forger, _) => clans::forge::command(play, who, command, argument),
        (Procedure::GuildBank, _) => guilds::bank::command(play, who, command, argument),
        (Procedure::Renamer, _) => clans::renames(play, who, command, argument),
        (Procedure::Keeper, Owner::Character(keeper)) => {
            shops::command(play, keeper, who, command, argument)
        }
        (Procedure::Board, _) => boards::hears(play, who, command, argument),
        (Procedure::Chests, _) => carrying::is_too_much(play, who, command, argument),
        (Procedure::Keeper, Owner::Room(_) | Owner::Item(_)) => false,
    };
    if takes {
        play.game.called.insert(Called::Procedure(procedure));
    }
    takes
}

/// Without this flag a monster has no procedure, whatever its kind has.
fn has_one<P>(play: &Play<'_, P>, who: CharacterId) -> bool {
    play.has_flag(who, MonsterFlags::SPEC)
}

impl<P> shops::Scene for Play<'_, P> {
    fn hour(&self) -> u8 {
        self.game.calendar.shows().hour()
    }

    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]) {
        let texts = self.texts();
        socials::act_out(self, &texts.deeds, who, command, argument);
    }
}

impl<P> bank::Scene for Play<'_, P> {
    fn sends_a_hunter(&mut self, level: u8) {
        let Some(kind) = bank::hunter(level) else {
            return;
        };
        let game = &mut *self.game;
        let Some(hall) = game.world.find_room(GUARD_HALL) else {
            return self.game.log(b"No guard hall for bounty hunters");
        };
        let made = newcomers::monster(kind, &mut game.world, &game.heart, &mut game.random);
        let Ok(hunter) = made else {
            let text = format!("Problem loading bounty hunter: {kind}");
            return self.game.log(text.as_bytes());
        };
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

impl<P> clans::forge::Scene for Play<'_, P> {
    fn gets_new(&mut self, who: CharacterId, kind: ItemNumber) -> Option<ItemId> {
        let game = &mut *self.game;
        let to = Place::Carried(who);
        newcomers::item(kind, to, &mut game.world, &game.heart, &mut game.random).ok()
    }
}

impl<P> guilds::Scene for Play<'_, P> {
    fn saves(&mut self, who: CharacterId) {
        presence::saves(self, who, false);
    }

    fn saves_here(&mut self, who: CharacterId) {
        presence::saves_here(self, who);
    }

    fn writes(&mut self, file: guilds::File, bytes: &[u8]) -> bool {
        let written = self.game.files.write_guilds(file, bytes);
        if let Err(why) = &written {
            self.game.log(format!("The guilds: {why}").as_bytes());
        }
        written.is_ok()
    }
}
