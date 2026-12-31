//! What is in the game now: the rooms, the characters and the items, each in one place.

use std::collections::BTreeMap;

use super::code::ItemKind;
use super::flags::RoomFlags;
use super::making::{self, Rolled};
use super::number::{ItemNumber, MonsterNumber, RoomNumber};
use super::template::{Definitions, ItemTemplate, MonsterTemplate, Programs, Room, RoomTraits};
use super::template::{KindRef, Numbered, Shop, Specials, Table, Target, Zone, empty};
use super::variables::Owner;
use crate::calendar::UnixTime;
use crate::random::Random;
use crate::save::{FileName, Installed};

mod all_items;
mod arena;
mod asleep;
mod away;
mod begun;
mod bodies;
mod character;
mod copied;
pub mod due;
mod duels;
mod election;
mod fights;
pub mod guilds;
mod index;
mod item;
mod kept;
mod known;
mod listeners;
mod lodging;
pub(crate) mod mayor;
pub mod money;
mod perishing;
mod places;
mod rhythm;
mod rites;
pub(crate) mod room_text;
mod room_timers;
mod sale;
pub mod tables;
pub mod trail;
mod variables;
mod within;

use all_items::AllItems;
use asleep::Asleep;
use away::Away;
use begun::Begun;
use bodies::Bodies;
use character::Who;
use duels::Decrees;
use fights::Fights;
use guilds::Guilds;
use index::RoomIndex;
use money::{Gold, Outside, Purse};
use places::Places;
use rites::Forests;
use room_timers::RoomTimers;

pub use crate::slot::Slot;
pub use arena::{Arena, Full, Id};
pub use asleep::sweep_clears;
pub(crate) use away::{FileVersion, WorldId};
pub use begun::{Lasting, Timer};
use bodies::Moved;
pub use bodies::{Back, CannotChange, Reformed, Shaped, ToSave};
pub(crate) use bodies::{Built, Store, Taking};
pub use character::{
    About, Aliases, Asked, Beginner, Build, Buried, CannotTakeIn, Causes, Character, Charm,
    Condition, Conditions, Death, Delivery, Dislikes, Down, EffectsMut, Energy, Feeling, Feelings,
    Feels, Group, Habits, Hunt, Kind, Life, Login, Monster, Newcomer, OwnFlags, PlayTime, Player,
    Poof, Reward, Search, Settled, Strikes, TooEarly, Trace, Traits, Unbound,
};
pub use character::{CurrentSkills, life, player};
pub(crate) use character::{GuildEntry, MORGUE, Mark, NO_ARMOR, Note, Nudge, lattimore, lessons};
pub use copied::Stale;
pub(crate) use copied::{Claim, Snapshot};
pub use duels::{Alms, Attack, Attacker, CannotAttack, Duellist, Duels, NoGuild, Team};
pub(crate) use election::{CannotBegin, CannotNominate, CannotVote, Election};
pub use fights::{CannotAim, Turn};
pub use guilds::{Charter, Guild, Role};
pub use item::{Corpse, Edge, Item, ItemTraits, Remains, Weight};
pub use kept::{At, Belonging, Rent};
pub use known::{Known, Renown};
pub use listeners::{CannotListen, Listeners};
pub use lodging::Lodged;
pub use money::Money;
pub use perishing::{HoursLeft, How as HowItPerishes, Perishing, Wear};
pub use places::EndsWithThem;
pub(crate) use places::Faded;
pub use places::Things;
pub use places::{
    CannotEnter, CannotFollow, CannotLeave, CannotMount, CannotPut, Entered, Given, Gone, Here,
    Left, Light, Place,
};
pub use rites::{Absorbing, Acting, Beat, Collected, Over, Performing, Rite, RiteId, Trap};
pub(crate) use rites::{ActiveAura, Pulsing, Wave};
pub use room_timers::RoomTimer;
pub(crate) use room_timers::WhatMoves;
#[cfg(kani)]
pub use room_timers::room_clocks;
pub use sale::{CannotBid, CannotOffer, ForSale, Lot, LotId};
pub(crate) use sale::{Ended, Others};

pub type RoomId = Id<Room>;
pub type CharacterId = Id<Character>;
pub type ItemId = Id<Item>;

/// The world while the game runs. It owns every room, character and item, and everything else
/// has their handles.
///
/// It can only be made of a whole [`Definitions`], so there is never a part of a world.
///
/// Who and what is where is in one table for both directions, and not in [`Character`] or
/// [`Item`]: neither can then say something else than the room or the bag does.
///
/// Nobody can copy it: who is there, what they own and all gold are there once.
#[derive(Debug)]
pub struct World {
    zones: Vec<Zone>,
    specials: Specials,
    shops: Vec<Shop>,
    programs: Programs,
    variables: variables::Kept,
    monsters: Kinds<MonsterTemplate>,
    items: Kinds<ItemTemplate>,
    rooms: Arena<Room>,
    by_number: RoomIndex,
    characters: Arena<Character>,
    things: AllItems,
    copy_image: Option<std::sync::Arc<copied::Snapshot>>,
    copy_claim: Option<copied::Claim>,
    copy_piles: BTreeMap<ItemId, BTreeMap<CharacterId, u32>>,
    waiting_deaths: std::collections::VecDeque<copied::Waiting>,
    copy_generation: Option<std::sync::Arc<()>>,
    places: Places,
    bodies: Bodies,
    asleep: Asleep,
    /// Which items count for the save of each player who has left, and for the letters of each.
    away: Away,
    known: Known,
    fights: Fights,
    gold: Gold,
    blackjack: tables::Table,
    decrees: Decrees,
    properties: u64,
    pawnshop: i32,
    guilds: Guilds,
    room_timers: RoomTimers,
    lessons: BTreeMap<lessons::Lesson, Vec<lessons::Offering>>,
    begun: Begun,
    listeners: Listeners,
    /// The magic that goes on by itself.
    rites: Arena<Rite>,
    forests: Forests,
    /// The estimate that all who seek the One Ring share.
    one_rings: Option<i32>,
    mayor: mayor::Mayor,
    lots: Arena<Lot>,
    election: Election,
}

/// The kinds of monsters, or of items, and how many there are of each.
#[derive(Clone, Debug)]
struct Kinds<T> {
    table: Table<T>,
    /// In the order of the table.
    counts: Vec<Count>,
}

/// How many there are of a kind of monster or item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Those in the world. A shape does not count, but a borrowed monster does.
    pub in_game: u32,
    /// Those in the saves of players who are not in the world, and in letters, if those were written
    /// since the start.
    pub in_files: u32,
    /// The most that a command of a zone allows, or -1.
    pub limit: i32,
    /// What was drawn when the first monster of the kind was made.
    pub rolled: Option<Rolled>,
}

impl Count {
    /// `number` of the server's tables.
    pub fn all(&self) -> i32 {
        let all = self.in_game.saturating_add(self.in_files);
        i32::try_from(all).unwrap_or(i32::MAX)
    }

    /// What a reset sees before a loaded player's possessions count
    /// or after Shift frees the new body's place. The world still owns them.
    pub(crate) fn before_entry(self, waiting: usize) -> i32 {
        let waiting = u32::try_from(waiting).unwrap_or(u32::MAX);
        let in_game = self.in_game.saturating_sub(waiting);
        Self { in_game, ..self }.all()
    }

    /// A pending Shift names the indexed kind and whether the player
    /// has already taken it. Once taken, the ordinary count is right.
    pub(crate) fn at_monster_reset(
        self,
        number: MonsterNumber,
        shifting: Option<(MonsterNumber, bool)>,
    ) -> i32 {
        let free = shifting.is_some_and(|(kind, taken)| kind == number && !taken);
        self.before_entry(usize::from(free))
    }

    /// Whether whoever keeps to the limit may bring another one. A kind that no zone brings has a limit of
    /// -1.
    pub fn has_room(&self) -> bool {
        self.all() < self.limit
    }
}

/// Where a pile that is not in the game has how much it is, in [`Item::values`]. In the game it has 0
/// there, and [`World::gold_in`] says it.
pub(crate) const COINS: usize = 0;

/// Why something with a number was not found. The number itself may be any: whether what a player
/// typed is a number at all is decided before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// No file describes it.
    Unknown,
    /// There is such a kind, but none of it is in the game.
    NoneInGame,
}

/// Why a room stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotRemove {
    /// It is gone already.
    Gone,
    /// Somebody or something is there, and has to go somewhere else first.
    InUse,
}

/// There is a room with this number already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberTaken(pub RoomId);

impl<T: Numbered> Kinds<T> {
    fn new(table: Table<T>) -> Kinds<T> {
        let empty = Count {
            limit: -1,
            ..Count::default()
        };
        let counts = vec![empty; table.len()];
        Kinds { table, counts }
    }

    fn allows(&mut self, number: T::Number, limit: i32) {
        if let Some(count) = self.count_mut(number) {
            count.limit = count.limit.max(limit);
        }
    }

    fn count(&self, number: impl Into<KindRef<T::Number>>) -> Option<&Count> {
        Some(&self.counts[self.table.place(number)?])
    }

    fn count_mut(&mut self, number: impl Into<KindRef<T::Number>>) -> Option<&mut Count> {
        Some(&mut self.counts[self.table.place(number)?])
    }

    /// The entry in this table is the one that gains or loses a copy.
    /// A thing of no kind counts nowhere.
    fn gains(&mut self, entry: KindRef<T::Number>) -> Option<()> {
        self.count_mut(entry)?.in_game += 1;
        Some(())
    }

    fn drops(&mut self, entry: KindRef<T::Number>) {
        if let Some(count) = self.count_mut(entry) {
            count.in_game -= 1;
        }
    }

    /// What a save or a waiting letter adds to a limit. Take it back from
    /// the very same entry when the file stops counting.
    fn file_counts(&mut self, entry: KindRef<T::Number>, counts: bool) {
        if let Some(count) = self.count_mut(entry) {
            match counts {
                true => count.in_files += 1,
                false => count.in_files -= 1,
            }
        }
    }
}

impl Kinds<MonsterTemplate> {
    /// A monster leaves or becomes a shape. When the shape itself leaves it no longer counts:
    /// `becomes_a_shape` and `extract_char`.
    fn loses(&mut self, body: &Character) {
        if let Some(entry) = body.monster_entry()
            && !body.is_shape()
        {
            self.drops(entry);
        }
    }
}

/// An arena is full after more things than a game can ever make.
fn enter<T>(arena: &mut Arena<T>, value: T) -> Id<T> {
    match arena.insert(value) {
        Ok(id) => id,
        // semguard: -nothing-stops-the-game -- Arena::default() issues 2^64 - 1 unique handles; exhaustion is unreachable
        Err(Full(_)) => panic!("no handle is left for something new"),
    }
}

impl World {
    /// A world with all its rooms, and with nobody and nothing in it. Each zone sleeps that can.
    pub fn new(definitions: Definitions) -> World {
        let mut monsters = Kinds::new(definitions.monsters.clone());
        let mut items = Kinds::new(definitions.items.clone());
        // renum_zone_table keeps the largest limit on the entry the number finds.
        // Another entry with the same number keeps its initial -1.
        for (kind, limit) in definitions.limits() {
            match kind {
                Target::Monster(number) => monsters.allows(number, limit),
                Target::Item(number) => items.allows(number, limit),
                Target::Room(_) | Target::ZoneOf(_) => (),
            }
        }
        let mut world = World {
            asleep: Asleep::at_the_start(&definitions.zones),
            zones: definitions.zones,
            specials: definitions.specials,
            shops: definitions.shops,
            programs: definitions.programs,
            variables: variables::Kept::default(),
            monsters,
            items,
            rooms: Arena::default(),
            by_number: RoomIndex::default(),
            characters: Arena::default(),
            things: AllItems::default(),
            copy_image: None,
            copy_claim: None,
            copy_piles: BTreeMap::new(),
            waiting_deaths: Default::default(),
            copy_generation: None,
            places: Places::default(),
            bodies: Bodies::default(),
            away: Away::default(),
            known: Known::default(),
            fights: Fights::default(),
            gold: Gold::default(),
            blackjack: tables::Table::default(),
            decrees: Decrees::default(),
            properties: 0,
            pawnshop: 0,
            guilds: Guilds::default(),
            room_timers: RoomTimers::default(),
            lessons: BTreeMap::new(),
            begun: Begun::default(),
            listeners: Listeners::default(),
            rites: Arena::default(),
            forests: Forests::default(),
            one_rings: None,
            mayor: mayor::Mayor::default(),
            lots: Arena::default(),
            election: Election::default(),
        };
        for room in definitions.rooms.into_values() {
            // The reader has kept the last definition for each number. If an
            // in-memory map repeats a number, keep the room already entered.
            let _ = world.enter_room(room);
        }
        world
    }

    // ---- The tables of the world ----

    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// Whether the game assigned procedures when it started. The scripts do
    /// their ordinary work in either case.
    pub fn has_specials(&self) -> bool {
        self.specials == Specials::Assigned
    }

    pub fn shops(&self) -> &[Shop] {
        &self.shops
    }

    /// Only owners with a replacement file change. Kept in step with the
    /// programs that actually run by `crate::program::Current::reread`.
    pub(crate) fn changes_programs(&mut self, fresh: Programs) {
        self.programs.monsters.extend(fresh.monsters);
        self.programs.items.extend(fresh.items);
        self.programs.rooms.extend(fresh.rooms);
        self.programs.zones.extend(fresh.zones);
    }

    pub fn programs(&self) -> &Programs {
        &self.programs
    }

    /// The number only when it would find this very monster kind.
    pub fn numbered_monster(&self, who: CharacterId) -> Option<MonsterNumber> {
        let entry = self.character(who)?.monster_entry()?;
        self.monster_kinds().indexed_number(entry)
    }

    /// Only a live room can own a program. A new room with the same number
    /// starts with none, even while the old program is still compiled.
    pub fn room_with_script(&self, room: RoomId) -> Option<RoomNumber> {
        let number = self.room(room)?.number();
        self.programs.rooms.contains_key(&number).then_some(number)
    }

    pub(crate) fn total_rooms(&self) -> usize {
        self.rooms.len()
    }

    pub(crate) fn total_monsters(&self) -> usize {
        self.characters()
            .filter(|(_, body)| !body.is_player())
            .count()
    }

    pub(crate) fn total_items(&self) -> usize {
        self.things.len()
    }

    /// A property counts as soon as the item gets it, even if the item is then thrown away.
    pub(super) fn count_property(&mut self, added: bool) {
        self.properties = self.properties.saturating_add(u64::from(added));
    }

    /// How many random properties have been added since the world began.
    pub fn total_properties(&self) -> u64 {
        self.properties
    }

    pub(crate) fn pawnshop_pays(&mut self, amount: u32) {
        self.pawnshop = self.pawnshop.wrapping_add_unsigned(amount);
    }

    pub(crate) fn pawnshop_paid(&self) -> i32 {
        self.pawnshop
    }

    pub fn monster_kinds(&self) -> &Table<MonsterTemplate> {
        &self.monsters.table
    }

    pub fn item_kinds(&self) -> &Table<ItemTemplate> {
        &self.items.table
    }

    /// Every entry in file order with its own count, also those that cannot be found by number.
    pub fn monster_index(&self) -> impl Iterator<Item = (&MonsterTemplate, &Count)> {
        self.monsters.table.iter().zip(&self.monsters.counts)
    }

    pub fn item_index(&self) -> impl Iterator<Item = (&ItemTemplate, &Count)> {
        self.items.table.iter().zip(&self.items.counts)
    }

    // ---- Rooms ----

    pub fn find_room(&self, number: RoomNumber) -> Option<RoomId> {
        self.by_number.all().get(&number).copied()
    }

    /// Where somebody is whom a program sends to this room: in the void if there is none with this
    /// number: `char_to_room`.
    pub fn find_room_or_void(&self, number: RoomNumber) -> Option<RoomId> {
        self.find_room(number)
            .or_else(|| self.find_room(RoomNumber::VOID))
    }

    pub fn room(&self, id: RoomId) -> Option<&Room> {
        self.rooms.get(id)
    }

    /// As weather and its announcements ask: `OUTSIDE`. A character nowhere is not
    /// outside. A sector called Inside alone does not put anybody indoors.
    pub(crate) fn outdoors(&self, who: CharacterId) -> bool {
        let room = self.room_of(who).and_then(|id| self.room(id));
        room.is_some_and(|room| !room.flags.has(RoomFlags::INDOORS))
    }

    /// All about the room that can change: see [`Known`](super::known::Known).
    pub fn room_mut(&mut self, id: RoomId) -> Option<&mut RoomTraits> {
        self.rooms.get_mut(id).map(Room::about_mut)
    }

    /// In the order of their numbers.
    pub fn rooms(&self) -> impl Iterator<Item = (RoomId, &Room)> {
        let rooms = self.by_number.all().values();
        rooms.filter_map(|id| Some((*id, self.rooms.get(*id)?)))
    }

    /// The highest number since startup. Even after a room goes, Scatter, magic
    /// and plants can still draw its number and skip it.
    pub fn highest_room(&self) -> Option<RoomNumber> {
        self.by_number.highest()
    }

    /// Adds a room, as a god can.
    pub fn enter_room(&mut self, room: Room) -> Result<RoomId, NumberTaken> {
        self.by_number.add(&mut self.rooms, room)
    }

    /// A room without anything, where there is none yet: `CreateOneRoom`.
    pub fn makes_a_room(&mut self, number: RoomNumber) -> Result<RoomId, NumberTaken> {
        self.enter_room(empty(number, &self.zones))
    }

    /// The room keeps its identity. Everybody and everything there stays.
    pub(crate) fn loads_room(&mut self, mut room: Room) {
        let Some(id) = self.find_room(room.number()) else {
            let added = self.enter_room(room);
            debug_assert!(added.is_ok(), "an unused number");
            return;
        };
        if let Some(here) = self.rooms.get_mut(id) {
            self.room_timers.stop(id);
            // Fields left out of the record keep the values set by a builder.
            room.river = room.river.or(here.river);
            room.most_monsters = room.most_monsters.or(here.most_monsters);
            *here = room;
        }
    }

    pub fn remove_room(&mut self, id: RoomId) -> Result<Room, CannotRemove> {
        if self.is_in_use(id) {
            return Err(CannotRemove::InUse);
        }
        self.ends_in(id);
        let room = self.rooms.remove(id).ok_or(CannotRemove::Gone)?;
        self.room_timers.stop(id);
        self.variables.forget(Owner::Room(id));
        self.by_number.remove(&room.number());
        self.programs.rooms.remove(&room.number());
        Ok(room)
    }

    // ---- Characters ----

    pub fn character(&self, id: CharacterId) -> Option<&Character> {
        self.characters.get(id)
    }

    /// Whether it is a player in their own body: not `IS_NPC`.
    pub fn is_themselves(&self, who: CharacterId) -> bool {
        self.character(who).is_some_and(|is| is.player().is_some())
    }

    /// From the newest to the oldest, as the server goes through them.
    pub fn characters(&self) -> impl Iterator<Item = (CharacterId, &Character)> {
        self.characters.iter().rev()
    }

    /// The one that came before `id`, whether that is still there or not. Who goes on with this
    /// comes to all who were there at the beginning and still are, and to nobody who came since.
    pub fn character_before(&self, id: CharacterId) -> Option<CharacterId> {
        self.characters.before(id)
    }

    /// Makes a monster: `make_mobile` in db.mobile.c.
    pub fn new_monster(
        &mut self,
        number: impl Into<KindRef<MonsterNumber>>,
        now: UnixTime,
        random: &mut impl Random,
    ) -> Result<CharacterId, Missing> {
        let entry = number.into();
        let place = self.monsters.table.place(entry).ok_or(Missing::Unknown)?;
        let template = self.monsters.table.find(entry).ok_or(Missing::Unknown)?;
        let count = &mut self.monsters.counts[place];
        let rolled = *count
            .rolled
            .get_or_insert_with(|| Rolled::new(template, random));
        let (monster, newcomer) = making::monster(template, rolled, now, random);
        self.enter_monster(monster, newcomer)
    }

    /// The same for one that is not quite as its kind has it.
    pub fn enter_monster(
        &mut self,
        monster: Monster,
        newcomer: Newcomer,
    ) -> Result<CharacterId, Missing> {
        self.monsters.gains(monster.entry).ok_or(Missing::Unknown)?;
        let who = Who::Monster(monster);
        Ok(self.enter_character(who, newcomer, Outside::New))
    }

    /// The body of a player, who has shown in [`crate::session`] that it is theirs, or whom a god
    /// brings in without a player. What their save counted for the limits of the zones counts no more.
    pub fn enter_player(
        &mut self,
        login: Login,
        newcomer: Newcomer,
        player: Player,
    ) -> CharacterId {
        self.save_counts(login.name().as_bytes(), false);
        self.note_player_entered(login.name().as_bytes());
        let who = Who::Player(login, Box::new(player));
        self.enter_character(who, newcomer, Outside::Save)
    }

    fn enter_character(&mut self, who: Who, new: Newcomer, from: Outside) -> CharacterId {
        let (character, money) = Character::new(who, new);
        let id = enter(&mut self.characters, character);
        // Whoever comes out of a save has effects, and each begins its hour now, the newest last.
        if let Some(who) = self.characters.get(id) {
            for (effect, is) in who.causes().effects().list().iter().rev() {
                self.begun.effect(id, *effect, is.due().pulses());
            }
        }
        self.brings(id, money, from);
        id
    }

    /// Takes a monster out of the world, as one that is cleaned away. What it had goes where `things`
    /// says, and its gold is in [`Left`]. Nothing else has to be told. If a god has borrowed it, they
    /// are back in their own body. The dead leave with [`World::let_go`], once, whoever else wants
    /// them away, or they [`vanish`](World::vanish).
    ///
    /// A player stays, in a shape too: see [`World::extract_saved`].
    pub fn extract_character(
        &mut self,
        id: CharacterId,
        things: Things,
    ) -> Result<(Character, Left), CannotLeave> {
        self.may_be_taken(id)?;
        self.extract_unsaved(id, things)
    }

    /// Whether [`extract_character`](World::extract_character) takes them, for whoever has to do something
    /// before that cannot be undone.
    pub fn may_be_taken(&self, id: CharacterId) -> Result<(), CannotLeave> {
        let own = self.character(self.whose(id)).ok_or(CannotLeave::Gone)?;
        if own.is_player() {
            return Err(CannotLeave::Unsaved);
        }
        self.living_bodies(id).map(drop)
    }

    /// A player leaves with all that they have, which is in their file for certain. That one says so,
    /// and nobody leaves without one:
    ///
    /// ```compile_fail,E0061
    /// use game::world::live::{CharacterId, World};
    /// fn leaves(world: &mut World, who: CharacterId) {
    ///     let _ = world.extract_saved(who);
    /// }
    /// ```
    ///
    /// They stay if it is that of somebody else. It has to be the last thing that is done with them:
    /// what they get between their save and this is in no file.
    ///
    /// What they own ends here, and what their file has counts from now on for the zones that make more
    /// of it. What a save does not keep is gone, and a zone can make it again.
    pub fn extract_saved(
        &mut self,
        id: CharacterId,
        saved: Installed,
    ) -> Result<(Character, Left), CannotLeave> {
        let own = self.character(self.whose(id)).ok_or(CannotLeave::Gone)?;
        let name = own.login().map(|login| login.name().as_bytes());
        if name.and_then(FileName::of).as_ref() != Some(saved.of()) {
            return Err(CannotLeave::Unsaved);
        }
        self.extract_unsaved(id, Things::Go)
    }

    /// Takes somebody out of the world as [`extract_character`](World::extract_character) does, and a
    /// player as well, although no save has what they are and own: whoever is deleted, or never came
    /// into the game.
    ///
    /// A player leaves with both bodies, whichever of them is named, and it is the own one that comes
    /// out.
    pub fn extract_unsaved(
        &mut self,
        id: CharacterId,
        things: Things,
    ) -> Result<(Character, Left), CannotLeave> {
        let bodies = self.living_bodies(id)?;
        self.goes_out(bodies, things)
    }

    /// Has the shape itself been named? A waiting body, even one
    /// that has a shape, leaves from where it is.
    pub(crate) fn leaves_as_a_shape(&self, id: CharacterId) -> Result<bool, CannotLeave> {
        let bodies = self.living_bodies(id)?;
        Ok(matches!(bodies.as_slice(), [shape, _] if *shape == id))
    }

    /// Both bodies of somebody, or the one that they have. The last is their own.
    fn living_bodies(&self, id: CharacterId) -> Result<Vec<CharacterId>, CannotLeave> {
        self.character(id).ok_or(CannotLeave::Gone)?;
        let own = self.whose(id);
        let mut bodies = vec![self.has_theirs(own), own];
        bodies.dedup();
        let is_dead = |id: &CharacterId| self.character(*id).is_some_and(|is| is.life().is_dead());
        if bodies.iter().any(is_dead) {
            return Err(CannotLeave::Dead);
        }
        Ok(bodies)
    }

    /// A monster takes itself out of the game while it dies, as a program for its death can. Nobody else
    /// can. It leaves no corpse, and whoever has the death finds nobody to bury. That the death is still
    /// being told is what `death` shows.
    ///
    /// A player cannot do this, in a shape neither: they would get away from what a death costs. A god
    /// who was in the monster is in their own body then, and has to read so: [`World::who_is`] says
    /// before whether there is one.
    pub fn vanish(
        &mut self,
        death: &Settled,
        things: Things,
    ) -> Result<(Character, Left), CannotLeave> {
        let id = death.who();
        let is = self.character(id).ok_or(CannotLeave::Gone)?;
        if is.is_player() {
            return Err(CannotLeave::Dead);
        }
        self.goes_out(vec![id], things)
    }

    /// The last of the bodies is their own.
    fn goes_out(
        &mut self,
        bodies: Vec<CharacterId>,
        things: Things,
    ) -> Result<(Character, Left), CannotLeave> {
        let own = *bodies.last().ok_or(CannotLeave::Gone)?;
        match things {
            Things::To(place) => {
                let handed = self.hand_over(&bodies, place);
                handed.map_err(CannotLeave::Things)?;
            }
            Things::Go => bodies.iter().for_each(|body| self.remove_belongings(*body)),
        }
        let (own, back) = self.come_back_to_go(own);
        let (character, left) = self.end_character(own).ok_or(CannotLeave::Gone)?;
        let shape = back.and_then(|back| back.from).map(|from| from.left);
        Ok((character, left.with(shape)))
    }

    /// What nobody has taken from them by now ends with them.
    fn end_character(&mut self, id: CharacterId) -> Option<(Character, Left)> {
        self.remove_belongings(id);
        let too_few = self.disarm_leaver(id);
        let character = self.characters.remove(id)?;
        self.note_character_ended(id);
        self.variables.forget(Owner::Character(id));
        self.monsters.loses(&character);
        let to = match character.kind() {
            Kind::Player => Outside::Save,
            Kind::Monster(_) => Outside::New,
        };
        if let Some(login) = character.login() {
            self.save_counts(login.name().as_bytes(), true);
        }
        self.leaves_the_minds(id, &character);
        let money = self.takes_along(id, to);
        let mut left = self.forget_character(id, money);
        left.ends.too_few += usize::from(too_few);
        Some((character, left))
    }

    /// The newest monster of a kind: `get_char_num` in find.c.
    pub fn newest_monster(&self, number: MonsterNumber) -> Result<CharacterId, Missing> {
        let table = &self.monsters.table;
        let wanted = table.place(number).ok_or(Missing::Unknown)?;
        let found = self.characters().find(|(_, one)| {
            one.monster_entry().and_then(|entry| table.place(entry)) == Some(wanted)
        });
        found.map(|(id, _)| id).ok_or(Missing::NoneInGame)
    }

    pub fn monster_count(&self, number: impl Into<KindRef<MonsterNumber>>) -> Option<&Count> {
        self.monsters.count(number)
    }

    // ---- Items ----

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.things.get(id)
    }

    /// All about the item that can change: see [`Known`](super::known::Known).
    pub fn item_mut(&mut self, id: ItemId) -> Option<&mut ItemTraits> {
        self.things.get_mut(id).map(Item::about_mut)
    }

    /// From the newest to the oldest, as the server goes through them.
    pub fn items(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        self.things.iter().rev()
    }

    /// The one that came before `id`, as [`World::character_before`].
    pub fn item_before(&self, id: ItemId) -> Option<ItemId> {
        self.things.before(id)
    }

    /// Takes in an item that was made from a template ([`making`]), or read from a save, or that
    /// is nothing that a file describes. It comes to this place, and is the first of those there; if
    /// it cannot, it does not come at all, and is no more. What is to be in it comes after it. It counts
    /// from now on.
    ///
    /// No item is ever nowhere. It does not come without a place,
    ///
    /// ```compile_fail,E0061
    /// use game::world::live::{Item, World};
    /// fn drops(world: &mut World, item: Item) {
    ///     world.add_item(item);
    /// }
    /// ```
    ///
    /// it leaves a place only for another ([`World::put`]) or with the world
    /// ([`World::remove_item`]), as nobody else has the lists,
    ///
    /// ```compile_fail,E0616
    /// use game::world::live::{ItemId, World};
    /// fn lifts(world: &mut World, item: ItemId) {
    ///     world.things.remove(item);
    /// }
    /// ```
    ///
    /// and nobody goes without a word about what they had:
    ///
    /// ```compile_fail,E0061
    /// use game::world::live::{CharacterId, World};
    /// fn vanishes(world: &mut World, who: CharacterId) {
    ///     world.extract_character(who);
    /// }
    /// ```
    pub fn add_item(&mut self, mut item: Item, place: Place) -> Result<ItemId, CannotPut> {
        self.may_come(place)?;
        item.hours.come();
        let entry = item.entry();
        let coins = (item.kind.known() == Some(ItemKind::Money)).then(|| {
            let coins = std::mem::take(&mut item.values[COINS]);
            coins.max(0).unsigned_abs()
        });
        let id = self.things.add(item, place)?;
        let _ = self.items.gains(entry);
        if let Some(coins) = coins {
            self.heaps(id, coins, Outside::Item);
        }
        self.is_put_on(id, place);
        Ok(id)
    }

    /// The [`values`](ItemTraits::values) of an item as a save has them: with the coins, if it is a pile
    /// of them.
    pub fn values_as_saved(&self, id: ItemId) -> Option<[i32; 4]> {
        let mut values = self.item(id)?.values;
        if let Some(coins) = self.gold_in(Purse::Pile(id)) {
            values[COINS] = coins as i32;
        }
        Some(values)
    }

    /// A god makes something else of a thing. In `change` the coins of a pile are the first of its values, as
    /// in a save, and afterwards it has as many as stand there, or is no pile any more. A container for drinks
    /// weighs what its kind does with what is in it, as after each sip: `weigh_drinkcon`.
    pub(crate) fn remodels(&mut self, id: ItemId, change: impl FnOnce(&mut ItemTraits)) {
        let coins = self.melts(id, Outside::Item);
        let Some(item) = self.things.get_mut(id) else {
            return;
        };
        let kind = self.items.table.find(item.entry());
        let is = item.about_mut();
        if let Some(coins) = coins {
            is.values[COINS] = coins.cast_signed();
        }
        let weighed = is.weight();
        change(is);
        let holds_drinks = is.kind == ItemKind::DrinkContainer.into();
        is.weight = match (kind.map(making::weight_of), is.weight) {
            (Some(empty @ Weight::Empty(_)), _) if holds_drinks => empty,
            (_, Weight::Empty(_)) => Weight::Always(weighed),
            (_, always) => always,
        };
        if is.kind == ItemKind::Money.into() {
            let coins = std::mem::take(&mut is.values[COINS]).max(0);
            self.heaps(id, coins.unsigned_abs(), Outside::Item);
        }
    }

    /// Takes an item out of the world, and with it all that is in it. They count no more. What
    /// should stay has to be put somewhere else before.
    pub fn remove_item(&mut self, id: ItemId) -> Option<Item> {
        let before = self.place(id);
        let gone: Vec<_> = self.things.remove(id).collect();
        let mut end = |(id, mut item): (ItemId, Item)| {
            self.variables.forget(Owner::Item(id));
            if let Some(coins) = self.melts(id, Outside::Item) {
                item.values[COINS] = coins.cast_signed();
            }
            self.items.drops(item.entry());
            item
        };
        let mut gone = gone.into_iter().map(&mut end);
        let item = gone.next();
        gone.for_each(drop);
        if let Some(Place::Lot(lot)) = before {
            self.has_lost_its_thing(lot);
        }
        item
    }

    fn remove_belongings(&mut self, who: CharacterId) {
        for item in self.belongings(who) {
            self.remove_item(item);
        }
    }

    /// The newest item of a kind: `get_obj_num` in db.utility.c.
    pub fn newest_item(&self, number: ItemNumber) -> Result<ItemId, Missing> {
        self.first_of_kind(number, self.items())
    }

    /// The first item of this kind in the place, as in get_obj_in_list_num.
    /// The ingredients of a brew and the X command of a zone use this search.
    pub(crate) fn item_of_kind_at(&self, number: ItemNumber, place: Place) -> Option<ItemId> {
        let here = self
            .items_in(place)
            .filter_map(|id| Some((id, self.item(id)?)));
        self.first_of_kind(number, here).ok()
    }

    fn first_of_kind<'a>(
        &'a self,
        number: ItemNumber,
        mut items: impl Iterator<Item = (ItemId, &'a Item)>,
    ) -> Result<ItemId, Missing> {
        let table = &self.items.table;
        let wanted = table.place(number).ok_or(Missing::Unknown)?;
        let found = items.find(|(_, item)| table.place(item.entry()) == Some(wanted));
        found.map(|(id, _)| id).ok_or(Missing::NoneInGame)
    }

    /// How many there are of a kind, which decides whether a zone brings another:
    ///
    /// ```
    /// use game::world::{live::World, number::ItemNumber};
    /// fn brings_another(world: &World, kind: ItemNumber) -> bool {
    ///     let count = world.item_count(kind);
    ///     count.is_some_and(|count| count.has_room())
    /// }
    /// ```
    ///
    /// Nobody can set it. An item counts from [`World::add_item`] to [`World::remove_item`],
    ///
    /// ```compile_fail,E0594
    /// use game::world::{live::World, number::ItemNumber};
    /// fn forget(world: &mut World, kind: ItemNumber) {
    ///     world.item_count(kind).unwrap().in_game = 0;
    /// }
    /// ```
    ///
    /// and what is in a file: a save while its owner is away, which only [`crate::player`] says, or a
    /// letter, which only [`crate::mail`] says:
    ///
    /// ```compile_fail,E0624
    /// use game::world::{live::World, number::ItemNumber};
    /// fn count_a_save_twice(world: &mut World, kind: ItemNumber) {
    ///     world.save_has(b"ann", [kind, kind].into_iter());
    /// }
    /// ```
    pub fn item_count(&self, number: impl Into<KindRef<ItemNumber>>) -> Option<&Count> {
        self.items.count(number)
    }

    // ---- Whether it all fits together ----

    /// Walks through everything and says what does not fit: for tests, and for a god who wants to
    /// know. It must always be nothing.
    pub fn check(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        for (number, id) in self.by_number.all() {
            if Some(*number) > self.highest_room() {
                wrong.push(format!("room {number} is out of reach"));
            }
            if self.rooms.get(*id).map(Room::number) != Some(*number) {
                wrong.push(format!("room {number} is not where it should be"));
            }
        }
        if self.by_number.all().len() != self.rooms.len() {
            wrong.push("a room cannot be found by its number".to_owned());
        }

        wrong.extend(self.check_lives());

        // By their place, as a number may be there twice: only one of the two is ever found.
        let mut monsters = vec![0; self.monsters.counts.len()];
        for (id, character) in self.characters.iter() {
            if let Some(entry) = character.monster_entry() {
                let number = entry.number();
                match self.monsters.table.place(entry) {
                    Some(place) => monsters[place] += u32::from(!character.is_player()),
                    None => wrong.push(format!("character {id:?} is of no kind: {number}")),
                }
            }
        }
        let kinds = self.monsters.table.iter().zip(&self.monsters.counts);
        for ((kind, count), there) in kinds.zip(monsters) {
            if count.in_game != there {
                wrong.push(format!("monster {} is there {there} times", kind.number));
            }
        }
        // An item may be of no kind.
        let mut items = vec![0; self.items.counts.len()];
        for (_, item) in self.things.iter() {
            if let Some(place) = self.items.table.place(item.entry()) {
                items[place] += 1;
            }
        }
        let kinds = self.items.table.iter().zip(&self.items.counts);
        for ((kind, count), there) in kinds.zip(items) {
            if count.in_game != there {
                wrong.push(format!("item {} is there {there} times", kind.number));
            }
        }
        wrong.extend(self.check_files());
        wrong.extend(self.check_places());
        wrong.extend(self.check_bodies());
        wrong.extend(self.check_fights());
        wrong.extend(self.check_gold());
        wrong.extend(self.check_lots());
        wrong.extend(self.check_table());
        wrong.extend(self.check_listeners());
        wrong.extend(self.check_rites());
        wrong
    }
}

#[cfg(kani)]
mod proofs;
