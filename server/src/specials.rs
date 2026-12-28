//! The procedures that are compiled in for a kind of monster or item, or for a room, as far as they take
//! commands before the game looks what these do for everybody. A keeper sells, a receptionist has rooms, the
//! bank keeps gold, a board has messages, a fountain has water, nobody gets all that is donated at once, a
//! room buys anything, sells corpses or pets, clears its floor or hears prayers, a portal or a berry leads to
//! another room, and somebody comes out of a lamp.
//!
//! Monsters take their turns in `game::monsters::procedures`. An unported turn counts as
//! `Part::SpecialProcedures`. A missing procedure for a room or item takes no command.

use std::collections::BTreeMap;

use game::behind::{self, Sells};
use game::berry::{self, BERRY};
use game::boards::{self, BoardNumber};
use game::channels::log::all_gods_read;
use game::commands::CommandNumber;
use game::dump::DUMPS;
use game::gateways::{self, Gateway};
use game::gods::stat;
use game::masters::Master;
use game::monsters::procedures::{self, Compiled};
use game::morgue::MORGUE;
use game::pawnshop::PAWNSHOP;
use game::pets::PET_SHOPS;
use game::player::saving::Kept;
use game::shapes::Still;
use game::world::live::{CharacterId, Item, ItemId, RoomId, World};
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

macro_rules! procedures {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// A procedure that acts on a command. Whoever brings one here also tells of it in a story, or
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
    /// The avatar exchanges three items for a mantle.
    Avatar,
    /// A wandering master offers training for equipment, gold and experience.
    DungeonMaster,
    /// A little orc in the outpost will accept gifts.
    Lattimore,
    /// The mayor can start the rounds without taking the command.
    Mayor,
    /// The room is a bank.
    Bank,
    /// Whoever eats the item is somewhere else.
    Berry,
    /// A monster may bar the way.
    Blocker,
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
    /// The monster mends armor.
    Mender,
    /// The room has the corpses of players behind it.
    Morgue,
    /// The monster reads a palm for gold.
    PalmReader,
    /// The room gives a little for anything.
    Pawnshop,
    /// The room has pets for sale behind it.
    PetShop,
    /// The statue in Fountain Square sells a practice for experience.
    PracticeMaster,
    /// Whoever prays in the room gets what is kept for them behind it.
    Prayers,
    /// The monster has rooms for whoever leaves.
    Receptionist,
    /// Here somebody gives a thing other words.
    Renamer,
    /// The monster takes commands away from mortal monsters.
    Tormentor,
    /// The monster is a pool or a cocoon, and maybe the shape of somebody who types this.
    Still,
    /// The room holds what people deposit.
    Storeroom,
}

/// A procedure of one that is there, with what it is about.
enum Found {
    /// The number of the room or of the item says all.
    Of(Procedure),
    Avatar(CharacterId),
    DungeonMaster(CharacterId),
    Lattimore(CharacterId),
    Emperor(CharacterId),
    Gate(CharacterId),
    Gateway(Gateway),
    Mender(CharacterId),
    Keeper(CharacterId),
    GuildMaster(Master),
    Receptionist(CharacterId),
    Still(CharacterId, &'static Still),
}

impl Found {
    fn procedure(&self) -> Procedure {
        match self {
            Found::Of(procedure) => *procedure,
            Found::Avatar(_) => Procedure::Avatar,
            Found::DungeonMaster(_) => Procedure::DungeonMaster,
            Found::Lattimore(_) => Procedure::Lattimore,
            Found::Emperor(_) => Procedure::Emperor,
            Found::Gate(_) | Found::Gateway(_) => Procedure::Gateway,
            Found::Mender(_) => Procedure::Mender,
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
        Owner::Room(room) => play.game.rooms.get(world, room).map(Found::Of),
        // Without this flag a monster has no procedure, whatever its kind has.
        Owner::Character(who) if !procedures::asked(world, who) => None,
        Owner::Character(who) => in_monster(world, who),
        Owner::Item(item) => assigned_item(world, item),
    }
}

/// Only the rooms there at boot receive a procedure. A later one with the same
/// number has its own handle. Nothing comes or goes from this table during play.
#[derive(Default)]
pub(crate) struct Rooms {
    assigned: BTreeMap<RoomId, Procedure>,
    store: game::storeroom::Storeroom,
}

impl Rooms {
    pub(crate) fn assign(world: &World) -> Self {
        if !world.has_specials() {
            return Self::default();
        }
        let placed =
            assignments().filter_map(|(number, what)| Some((world.find_room(number)?, what)));
        Self {
            assigned: placed.collect(),
            store: game::storeroom::Storeroom::default(),
        }
    }

    fn get(&self, world: &World, room: RoomId) -> Option<Procedure> {
        world.room(room)?;
        self.assigned.get(&room).copied()
    }
}

/// What the table assigns to this number at boot. Used by the comparison with spec_assign.c.
pub fn of_room(number: RoomNumber) -> Option<Procedure> {
    assignments()
        .rev()
        .find_map(|(at, what)| (at == number).then_some(what))
}

fn assignments() -> impl DoubleEndedIterator<Item = (RoomNumber, Procedure)> {
    const ALL: &[(Procedure, &[RoomNumber])] = &[
        (Procedure::Altar, &ALTARS),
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
        (Procedure::Storeroom, &[game::storeroom::ROOM]),
    ];
    ALL.iter()
        .flat_map(|&(what, numbers)| numbers.iter().map(move |&number| (number, what)))
}

/// What a monster has by its kind.
pub fn of_monster(world: &World, who: CharacterId) -> Option<Procedure> {
    in_monster(world, who).map(|found| found.procedure())
}

/// What the list assigns to the number. For an item in play use assigned_item.
pub fn of_item(item: &Item) -> Option<Procedure> {
    in_item(item).map(|found| found.procedure())
}

fn in_monster(world: &World, who: CharacterId) -> Option<Found> {
    match procedures::of(world, who)? {
        Compiled::StatTeller => Some(Found::Of(Procedure::PalmReader)),
        Compiled::Mayor => Some(Found::Of(Procedure::Mayor)),
        Compiled::PracticeMaster => Some(Found::Of(Procedure::PracticeMaster)),
        Compiled::ShopKeeper => Some(Found::Keeper(who)),
        Compiled::Receptionist => Some(Found::Receptionist(who)),
        Compiled::GateProc => Some(Found::Gate(who)),
        Compiled::Blocker => Some(Found::Of(Procedure::Blocker)),
        Compiled::LiquidProc => Some(Found::Still(who, &Still::POOL)),
        Compiled::Tormentor => Some(Found::Of(Procedure::Tormentor)),
        Compiled::CocoonProc => Some(Found::Still(who, &Still::COCOON)),
        Compiled::RepairGuy => Some(Found::Mender(who)),
        Compiled::AvatarMallune => Some(Found::Avatar(who)),
        Compiled::DungeonMaster => Some(Found::DungeonMaster(who)),
        Compiled::Lattimore => Some(Found::Lattimore(who)),
        Compiled::MobHeroRing => Some(Found::Emperor(who)),
        _ => {
            let master = Master::of(world, who).map(Found::GuildMaster);
            master.or_else(|| Gateway::of_monster(world, who).map(Found::Gateway))
        }
    }
}

/// Both commands and Stat ask if this is the entry assigned at boot.
fn assigned_item(world: &World, id: ItemId) -> Option<Found> {
    if !world.has_specials() {
        return None;
    }
    let item = world.item(id)?;
    world.item_kinds().indexed_number(item.entry())?;
    in_item(item)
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
    let mut started = false;
    let takes = match found {
        Found::Avatar(avatar) => {
            game::monsters::mallune::command(play, avatar, who, command, argument)
        }
        Found::Lattimore(orc) => {
            game::monsters::lattimore::command(play, orc, who, command, argument)
        }
        Found::DungeonMaster(master) => {
            game::monsters::dungeon::command(play, master, who, command, argument)
        }
        Found::Emperor(emperor) => hero_ring::emperor(play, emperor, who, command),
        Found::Mender(mender) => {
            game::monsters::mending::command(play, mender, who, command, argument)
        }
        Found::Keeper(keeper) => shops::command(play, keeper, who, command, argument),
        Found::GuildMaster(master) => masters::command(play, master, who, command, argument),
        Found::Receptionist(receptionist) => inn::command(play, receptionist, who, command),
        Found::Gate(gate) => gateways::gates::hears(play, gate, who, command, argument),
        Found::Gateway(gateway) => gateways::hears(play, gateway, who, command, argument),
        Found::Still(it, still) => still.hears(play, it, who, command, argument),
        Found::Of(procedure) => match procedure {
            Procedure::Altar => clans::altar(play, who, command, argument),
            Procedure::Bank => bank::command(play, who, command, argument),
            Procedure::Berry => berry::hears(play, who, command, argument),
            Procedure::Blocker => game::monsters::blockers::command(play, who, command),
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
            Procedure::PalmReader => game::monsters::palm::command(play, who, command),
            Procedure::Pawnshop => pawnshop::command(play, who, command, argument),
            Procedure::PetShop => behind::command(play, Sells::Pets, who, command, argument),
            Procedure::PracticeMaster => masters::statue(play, who, command, argument),
            Procedure::Prayers => prayers::hears(play, who, command),
            Procedure::Renamer => clans::renames(play, who, command, argument),
            Procedure::Storeroom => {
                let visit = play.game.rooms.store.hears(command);
                visit.answers(play, who, argument)
            }
            Procedure::Mayor => {
                started = game::monsters::mayor::hears(play);
                false
            }
            Procedure::Tormentor => game::monsters::torments(&play.game.world, who),
            Procedure::Avatar
            | Procedure::DungeonMaster
            | Procedure::Lattimore
            | Procedure::Emperor
            | Procedure::Gateway
            | Procedure::GuildMaster
            | Procedure::Mender
            | Procedure::Keeper
            | Procedure::Receptionist
            | Procedure::Still => false,
        },
    };
    if takes || started {
        play.game.called.insert(Called::Procedure(procedure));
    }
    takes
}

impl<P> stat::Scene for Play<'_, P> {
    fn has_procedure(&self, of: Owner) -> bool {
        let world = &self.game.world;
        match of {
            Owner::Character(who) => procedures::of(world, who).is_some(),
            Owner::Item(item) => assigned_item(world, item).is_some(),
            Owner::Room(room) => self.game.rooms.get(world, room).is_some(),
        }
    }
}

impl<P> shops::Scene for Play<'_, P> {}

impl<P> game::calendar::Daytime for Play<'_, P> {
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

impl<P> guilds::Scene for Play<'_, P> {
    fn writes(&mut self, file: guilds::File, bytes: &[u8]) -> bool {
        let written = self.game.files.write_guilds(file, bytes);
        if let Err(why) = &written {
            all_gods_read(self, why);
        }
        written.is_ok()
    }
}
