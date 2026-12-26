//! The procedures that are compiled in for a kind of monster or item, or for a room, as far as they take
//! commands before the game looks what these do for everybody. A keeper sells, a receptionist has rooms, the
//! bank keeps gold, a board has messages, a fountain has water, nobody gets all that is donated at once, a
//! room buys anything, sells corpses or pets, clears its floor or hears prayers, a portal or a berry leads to
//! another room, and somebody comes out of a lamp.
//!
//! Those of monsters that are not here yet count as `Part::SpecialProcedures` in each of their turns. Those
//! of rooms and of items that are not here take nothing, and nobody counts that.

use game::behind::{self, Sells};
use game::berry::{self, BERRY};
use game::boards::{self, BoardNumber};
use game::channels::log::all_gods_read;
use game::commands::CommandNumber;
use game::dump::DUMPS;
use game::gateways::{self, Gateway};
use game::masters::Master;
use game::monsters::procedures::{self, Compiled};
use game::morgue::MORGUE;
use game::movement::come_into;
use game::newcomers::{self, Making};
use game::pawnshop::PAWNSHOP;
use game::pets::PET_SHOPS;
use game::player::saving::Kept;
use game::shapes::Still;
use game::telling::{Act, Telling, To};
use game::world::flags::MonsterFlags;
use game::world::live::{CharacterId, Item, World};
use game::world::number::RoomNumber;
use game::{
    bank, carrying, clans, drinking, dump, guilds, hero_ring, inn, lamp, masters, pawnshop,
    prayers, presence, shops, socials,
};

use crate::acting::Owner;
use crate::game::Called;
use crate::play::Play;

/// In the first city, and in that of the dwarves.
const BANKS: [RoomNumber; 2] = [RoomNumber(2638), RoomNumber(13521)];
/// The altars of the clans, the shops with copies of what they have, and those that give a thing other words.
const ALTARS: [RoomNumber; 2] = [RoomNumber(10620), RoomNumber(10657)];
const COPIERS: [RoomNumber; 2] = [RoomNumber(10422), RoomNumber(10622)];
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
    /// Whoever eats the item is somewhere else.
    Berry,
    /// The item is a board.
    Board,
    /// The room has the chests for what somebody donates.
    Chests,
    /// The room has copies of what a clan keeps.
    Copier,
    /// Whatever lies in the room vanishes.
    Dump,
    /// The monster looks for the hero of the land.
    Emperor,
    /// The room has a fountain.
    Fountain,
    /// Here somebody makes one weapon of two.
    Forger,
    /// The item or the monster leads to another room.
    Gateway,
    /// The room is the bank of the guilds.
    GuildBank,
    /// The item is the ring of the hero.
    HeroRing,
    /// The monster has a shop.
    Keeper,
    /// Whoever comes out of the item serves whoever wears it.
    Lamp,
    /// The monster raises and teaches the people of its class.
    GuildMaster,
    /// The room has the corpses of players behind it.
    Morgue,
    /// The room gives a little for anything.
    Pawnshop,
    /// The room has pets for sale behind it.
    PetShop,
    /// Whoever prays in the room gets what is kept for them behind it.
    Prayers,
    /// The monster has rooms for whoever leaves.
    Receptionist,
    /// Here somebody gives a thing other words.
    Renamer,
    /// The monster is a pool or a cocoon, and maybe the shape of somebody who types this.
    Still,
}

/// A procedure of one that is there, with what it is about.
enum Found {
    /// The number of the room or of the item says all.
    Of(Procedure),
    Emperor(CharacterId),
    Gateway(Gateway),
    Keeper(CharacterId),
    GuildMaster(Master),
    Receptionist(CharacterId),
    Still(CharacterId, &'static Still),
}

impl Found {
    fn procedure(&self) -> Procedure {
        match self {
            Found::Of(procedure) => *procedure,
            Found::Emperor(_) => Procedure::Emperor,
            Found::Gateway(_) => Procedure::Gateway,
            Found::Keeper(_) => Procedure::Keeper,
            Found::GuildMaster(_) => Procedure::GuildMaster,
            Found::Receptionist(_) => Procedure::Receptionist,
            Found::Still(..) => Procedure::Still,
        }
    }
}

/// What this one has.
fn found<P>(play: &Play<'_, P>, owner: Owner) -> Option<Found> {
    let world = &play.game.world;
    match owner {
        Owner::Room(room) => of_room(world.room(room)?.number()).map(Found::Of),
        // Without this flag a monster has no procedure, whatever its kind has.
        Owner::Character(who) if !play.has_flag(who, MonsterFlags::SPEC) => None,
        Owner::Character(who) => in_monster(world, who),
        Owner::Item(item) => in_item(world.item(item)?),
    }
}

/// What the room with this number has.
pub fn of_room(number: RoomNumber) -> Option<Procedure> {
    let all = [
        (Procedure::Altar, &ALTARS[..]),
        (Procedure::Bank, &BANKS),
        (Procedure::Chests, &[carrying::DONATIONS]),
        (Procedure::Copier, &COPIERS),
        (Procedure::Dump, &DUMPS),
        (Procedure::Forger, &[FORGER]),
        (Procedure::Fountain, &drinking::FOUNTAINS),
        (Procedure::GuildBank, &[VAULT]),
        (Procedure::Morgue, &[MORGUE]),
        (Procedure::Pawnshop, &[PAWNSHOP]),
        (Procedure::PetShop, &PET_SHOPS),
        (Procedure::Prayers, &[prayers::ALTAR]),
        (Procedure::Renamer, &RENAMERS),
    ];
    let is_here = |(_, rooms): &(_, &[RoomNumber])| rooms.contains(&number);
    all.into_iter()
        .find(is_here)
        .map(|(procedure, _)| procedure)
}

/// What a monster has by its kind.
pub fn of_monster(world: &World, who: CharacterId) -> Option<Procedure> {
    in_monster(world, who).map(|found| found.procedure())
}

/// What an item has by its kind.
pub fn of_item(item: &Item) -> Option<Procedure> {
    in_item(item).map(|found| found.procedure())
}

fn in_monster(world: &World, who: CharacterId) -> Option<Found> {
    match procedures::of(world, who)? {
        Compiled::ShopKeeper => Some(Found::Keeper(who)),
        Compiled::Receptionist => Some(Found::Receptionist(who)),
        Compiled::LiquidProc => Some(Found::Still(who, &Still::POOL)),
        Compiled::CocoonProc => Some(Found::Still(who, &Still::COCOON)),
        Compiled::MobHeroRing => Some(Found::Emperor(who)),
        _ => {
            let master = Master::of(world, who).map(Found::GuildMaster);
            master.or_else(|| Gateway::of_monster(world, who).map(Found::Gateway))
        }
    }
}

fn in_item(item: &Item) -> Option<Found> {
    match item.number() {
        BERRY => Some(Found::Of(Procedure::Berry)),
        hero_ring::RING => Some(Found::Of(Procedure::HeroRing)),
        number if BoardNumber::of(number).is_some() => Some(Found::Of(Procedure::Board)),
        number if lamp::is_lamp(number) => Some(Found::Of(Procedure::Lamp)),
        _ => Gateway::of_item(item).map(Found::Gateway),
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
    let Some(found) = found(play, owner) else {
        return false;
    };
    let procedure = found.procedure();
    let takes = match found {
        Found::Emperor(emperor) => hero_ring::emperor(play, emperor, who, command),
        Found::Keeper(keeper) => shops::command(play, keeper, who, command, argument),
        Found::GuildMaster(master) => masters::command(play, master, who, command, argument),
        Found::Receptionist(receptionist) => inn::command(play, receptionist, who, command),
        Found::Gateway(gateway) => gateways::hears(play, gateway, who, command, argument),
        Found::Still(it, still) => still.hears(play, it, who, command, argument),
        Found::Of(procedure) => match procedure {
            Procedure::Altar => clans::altar(play, who, command, argument),
            Procedure::Bank => bank::command(play, who, command, argument),
            Procedure::Berry => berry::hears(play, who, command, argument),
            Procedure::Board => boards::hears(play, who, command, argument),
            Procedure::Chests => carrying::is_too_much(play, who, command, argument),
            Procedure::Copier => clans::copies::command(play, who, command, argument),
            Procedure::Dump => dump::command(play, who, command, argument),
            Procedure::Forger => clans::forge::command(play, who, command, argument),
            Procedure::Fountain => drinking::at_a_fountain(play, who, command, argument),
            Procedure::GuildBank => guilds::bank::command(play, who, command, argument),
            Procedure::HeroRing => hero_ring::ring(play, who, command, argument),
            Procedure::Lamp => {
                matches!(owner, Owner::Item(lamp) if lamp::hears(play, lamp, who, command, argument))
            }
            Procedure::Morgue => behind::command(play, Sells::Corpses, who, command, argument),
            Procedure::Pawnshop => pawnshop::command(play, who, command, argument),
            Procedure::PetShop => behind::command(play, Sells::Pets, who, command, argument),
            Procedure::Prayers => prayers::hears(play, who, command),
            Procedure::Renamer => clans::renames(play, who, command, argument),
            Procedure::Emperor
            | Procedure::Gateway
            | Procedure::GuildMaster
            | Procedure::Keeper
            | Procedure::Receptionist
            | Procedure::Still => false,
        },
    };
    if takes {
        play.game.called.insert(Called::Procedure(procedure));
    }
    takes
}

impl<P> shops::Scene for Play<'_, P> {
    fn hour(&self) -> u8 {
        self.game.calendar.shows().hour()
    }
}

impl<P> socials::Acting for Play<'_, P> {
    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]) {
        let texts = self.texts();
        socials::act_out(self, &texts.deeds, who, command, argument);
    }
}

impl<P> inn::Scene for Play<'_, P> {
    fn is_at_auction(&self, who: CharacterId) -> bool {
        presence::Scene::is_in_the_auction(self, who)
    }

    fn leaves(&mut self, who: CharacterId, kept: Kept) {
        presence::leaves(self, who, kept);
    }
}

impl<P> bank::Scene for Play<'_, P> {
    fn sends_a_hunter(&mut self, level: u8) {
        let Some(kind) = bank::hunter(level) else {
            return;
        };
        let Some(hall) = self.game.world.find_room(GUARD_HALL) else {
            return all_gods_read(self, "No guard hall for bounty hunters");
        };
        let Ok(hunter) = newcomers::monster(kind, &mut self.parts()) else {
            let text = format!("Problem loading bounty hunter: {kind}");
            return all_gods_read(self, &text);
        };
        // There is no reason why not: a zone sleeps for players only.
        let _ = come_into(self, hunter, hall);
        self.act(&Act::new("You hear a soft 'pop!'", hunter), To::Room);
        let text = format!("Launching bounty hunter {kind}");
        all_gods_read(self, &text);
    }
}

impl<P> guilds::Scene for Play<'_, P> {
    fn writes(&mut self, file: guilds::File, bytes: &[u8]) -> bool {
        let written = self.game.files.write_guilds(file, bytes);
        if let Err(why) = &written {
            all_gods_read(self, &format!("The guilds: {why}"));
        }
        written.is_ok()
    }
}
