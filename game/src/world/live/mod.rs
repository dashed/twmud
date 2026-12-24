//! What is in the game now: the rooms, the characters and the items, each in one place.

use std::collections::BTreeMap;

use super::making::{self, Rolled};
use super::number::{ItemNumber, MonsterNumber, RoomNumber};
use super::template::{Definitions, ItemTemplate, MonsterTemplate, Programs, Room, Shop, Table};
use super::template::{Numbered, Target, Zone};
use crate::random::Random;

mod arena;
mod causes;
mod character;
pub mod due;
mod energy;
mod item;
pub mod life;
pub mod money;
mod places;

use places::Places;

pub use crate::slot::Slot;
pub use arena::{Arena, Birth, Full, Id};
pub use causes::{Causes, EffectsMut};
pub use character::{About, Character, Conditions, Kind, Newcomer, Traits};
pub use energy::Energy;
pub use item::Item;
pub use life::Life;
pub use money::Money;
pub use places::{CannotFollow, CannotMount, CannotPut, Gone, Left, Light, Place};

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
#[derive(Clone, Debug)]
pub struct World {
    zones: Vec<Zone>,
    shops: Vec<Shop>,
    programs: Programs,
    monsters: Kinds<MonsterTemplate>,
    items: Kinds<ItemTemplate>,
    rooms: Arena<Room>,
    by_number: BTreeMap<RoomNumber, RoomId>,
    characters: Arena<Character>,
    things: Arena<Item>,
    places: Places,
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
    /// Those in the game that were counted when they came.
    pub in_game: u32,
    /// Those in the saves of players who are not playing. It is below 0 when one came out of a save
    /// that nobody had counted.
    pub elsewhere: i32,
    /// The most that a command of a zone allows, or -1.
    pub limit: i32,
    /// What was drawn when the first monster of the kind was made.
    pub rolled: Option<Rolled>,
}

impl Count {
    /// `number` of the server's tables.
    pub fn all(&self) -> i32 {
        self.elsewhere.saturating_add_unsigned(self.in_game)
    }
}

/// Whether an item that comes or goes changes how many of its kind there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// It is new, or gone for good.
    Changes,
    /// It comes out of the save of a player or goes into it, and counts all the time.
    Stays,
}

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
    fn new(table: Table<T>, limit: impl Fn(T::Number) -> i32) -> Kinds<T> {
        let count = |kind: &T| Count {
            limit: limit(kind.number()),
            ..Count::default()
        };
        let counts = table.iter().map(count).collect();
        Kinds { table, counts }
    }

    fn count(&self, number: T::Number) -> Option<&Count> {
        Some(&self.counts[self.table.place(number)?])
    }

    fn count_mut(&mut self, number: T::Number) -> Option<&mut Count> {
        Some(&mut self.counts[self.table.place(number)?])
    }
}

/// An arena is full after more things than a game can ever make.
fn enter<T>(arena: &mut Arena<T>, value: T) -> Id<T> {
    match arena.insert(value) {
        Ok(id) => id,
        Err(Full(_)) => panic!("no handle is left for something new"),
    }
}

impl World {
    /// A world with all its rooms, and with nobody and nothing in it.
    pub fn new(definitions: Definitions) -> World {
        let limit = |kind| definitions.limit(kind);
        let monsters = definitions.monsters.clone();
        let monsters = Kinds::new(monsters, |number| limit(Target::Monster(number)));
        let items = definitions.items.clone();
        let items = Kinds::new(items, |number| limit(Target::Item(number)));
        let mut world = World {
            zones: definitions.zones,
            shops: definitions.shops,
            programs: definitions.programs,
            monsters,
            items,
            rooms: Arena::default(),
            by_number: BTreeMap::new(),
            characters: Arena::default(),
            things: Arena::default(),
            places: Places::default(),
        };
        for (number, room) in definitions.rooms {
            let id = enter(&mut world.rooms, room);
            world.by_number.insert(number, id);
        }
        world
    }

    // ---- What does not change ----

    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    pub fn shops(&self) -> &[Shop] {
        &self.shops
    }

    pub fn programs(&self) -> &Programs {
        &self.programs
    }

    pub fn monster_kinds(&self) -> &Table<MonsterTemplate> {
        &self.monsters.table
    }

    pub fn item_kinds(&self) -> &Table<ItemTemplate> {
        &self.items.table
    }

    // ---- Rooms ----

    pub fn find_room(&self, number: RoomNumber) -> Option<RoomId> {
        self.by_number.get(&number).copied()
    }

    pub fn room(&self, id: RoomId) -> Option<&Room> {
        self.rooms.get(id)
    }

    pub fn room_mut(&mut self, id: RoomId) -> Option<&mut Room> {
        self.rooms.get_mut(id)
    }

    /// In the order of their numbers.
    pub fn rooms(&self) -> impl Iterator<Item = (RoomId, &Room)> {
        let rooms = self.by_number.values();
        rooms.filter_map(|id| Some((*id, self.rooms.get(*id)?)))
    }

    /// Adds a room, as a god can.
    pub fn enter_room(&mut self, room: Room) -> Result<RoomId, NumberTaken> {
        let number = room.number();
        if let Some(there) = self.find_room(number) {
            return Err(NumberTaken(there));
        }
        let id = enter(&mut self.rooms, room);
        self.by_number.insert(number, id);
        Ok(id)
    }

    pub fn remove_room(&mut self, id: RoomId) -> Result<Room, CannotRemove> {
        if self.is_in_use(id) {
            return Err(CannotRemove::InUse);
        }
        let room = self.rooms.remove(id).ok_or(CannotRemove::Gone)?;
        self.by_number.remove(&room.number());
        Ok(room)
    }

    // ---- Characters ----

    pub fn character(&self, id: CharacterId) -> Option<&Character> {
        self.characters.get(id)
    }

    /// What anybody may write. For everything else see the table in [`character`].
    pub fn about_mut(&mut self, id: CharacterId) -> Option<&mut About> {
        Some(&mut self.characters.get_mut(id)?.about)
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
        number: MonsterNumber,
        random: &mut impl Random,
    ) -> Result<CharacterId, Missing> {
        let place = self.monsters.table.place(number).ok_or(Missing::Unknown)?;
        let template = self.monsters.table.find(number).ok_or(Missing::Unknown)?;
        let count = &mut self.monsters.counts[place];
        let rolled = *count
            .rolled
            .get_or_insert_with(|| Rolled::new(template, random));
        let monster = making::monster(template, rolled, random);
        count.in_game += 1;
        let monster = Character::new(Kind::Monster(template.number), monster);
        Ok(enter(&mut self.characters, monster))
    }

    pub fn enter_player(&mut self, player: Newcomer) -> CharacterId {
        enter(&mut self.characters, Character::new(Kind::Player, player))
    }

    /// Takes somebody out of the world: who died, who left, or a monster that is cleaned away.
    /// Nothing else has to be told, but what they had is still there and nowhere.
    pub fn remove_character(&mut self, id: CharacterId) -> Option<(Character, Left)> {
        let character = self.characters.remove(id)?;
        if let Kind::Monster(number) = character.kind()
            && let Some(count) = self.monsters.count_mut(number)
        {
            count.in_game -= 1;
        }
        Some((character, self.forget_character(id)))
    }

    /// The newest monster of a kind: `get_char_num` in find.c.
    pub fn newest_monster(&self, number: MonsterNumber) -> Result<CharacterId, Missing> {
        self.monsters.table.find(number).ok_or(Missing::Unknown)?;
        let found = self
            .characters()
            .find(|(_, one)| one.kind() == Kind::Monster(number));
        found.map(|(id, _)| id).ok_or(Missing::NoneInGame)
    }

    pub fn monster_count(&self, number: MonsterNumber) -> Option<&Count> {
        self.monsters.count(number)
    }

    // ---- Items ----

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.things.get(id)
    }

    pub fn item_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        self.things.get_mut(id)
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
    /// is nothing that a file describes.
    pub fn enter_item(&mut self, item: Item, counting: Counting) -> ItemId {
        if let Some(count) = self.items.count_mut(item.number()) {
            match counting {
                Counting::Changes => {}
                Counting::Stays => count.elsewhere -= 1,
            }
            count.in_game += 1;
        }
        enter(&mut self.things, item)
    }

    /// Takes an item out of the world: one that is used up, or that goes into a save. All that is
    /// in it goes too, and is counted in the same way. What should stay has to be put somewhere
    /// else before.
    pub fn remove_item(&mut self, id: ItemId, counting: Counting) -> Option<Item> {
        self.item(id)?;
        let mut all = self.forget_item(id).into_iter();
        let mut end = |id| {
            let item = self.things.remove(id)?;
            if let Some(count) = self.items.count_mut(item.number()) {
                count.in_game -= 1;
                match counting {
                    Counting::Changes => {}
                    Counting::Stays => count.elsewhere += 1,
                }
            }
            Some(item)
        };
        let item = end(all.next()?);
        for inside in all {
            end(inside);
        }
        item
    }

    /// The newest item of a kind: `get_obj_num` in db.utility.c.
    pub fn newest_item(&self, number: ItemNumber) -> Result<ItemId, Missing> {
        self.items.table.find(number).ok_or(Missing::Unknown)?;
        let found = self.items().find(|(_, item)| item.number() == number);
        found.map(|(id, _)| id).ok_or(Missing::NoneInGame)
    }

    pub fn item_count(&self, number: ItemNumber) -> Option<&Count> {
        self.items.count(number)
    }

    // ---- Whether it all fits together ----

    /// Walks through everything and says what does not fit: for tests, and for a god who wants to
    /// know. It must always be nothing.
    pub fn check(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let arenas = [
            ("rooms", self.rooms.check()),
            ("characters", self.characters.check()),
            ("items", self.things.check()),
        ];
        for (which, checked) in arenas {
            wrong.extend(checked.err().map(|what| format!("{which}: {what}")));
        }
        for (number, id) in &self.by_number {
            if self.rooms.get(*id).map(Room::number) != Some(*number) {
                wrong.push(format!("room {number} is not where it should be"));
            }
        }
        if self.by_number.len() != self.rooms.len() {
            wrong.push("a room cannot be found by its number".to_owned());
        }

        let mut monsters = vec![0; self.monsters.counts.len()];
        for (id, character) in self.characters.iter() {
            if let Kind::Monster(number) = character.kind() {
                match self.monsters.table.place(number) {
                    Some(place) => monsters[place] += 1,
                    None => wrong.push(format!("character {id:?} is of no kind: {number}")),
                }
            }
        }
        for (kind, there) in self.monsters.table.iter().zip(monsters) {
            let count = self.monsters.count(kind.number);
            if count.is_some_and(|count| count.in_game != there) {
                wrong.push(format!("monster {} is there {there} times", kind.number));
            }
        }
        // An item may be of no kind.
        let mut items = vec![0; self.items.counts.len()];
        for (_, item) in self.things.iter() {
            if let Some(place) = self.items.table.place(item.number()) {
                items[place] += 1;
            }
        }
        for (kind, there) in self.items.table.iter().zip(items) {
            let count = self.items.count(kind.number);
            if count.is_some_and(|count| count.in_game != there) {
                wrong.push(format!("item {} is there {there} times", kind.number));
            }
        }
        wrong.extend(self.check_places());
        wrong
    }
}
