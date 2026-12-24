//! A small land that a test makes: rooms, and who and what is in them. It is laid out in the C++ server
//! (`drive/land.h`) and in the world of `game`, where the two are then asked the same.

use game::find::unseen::Bodies;
use game::sight::{Rank, View};
use game::world::flags::{AffectFlags, ItemFlags, MonsterFlags, RoomFlags};
use game::world::live::player::Player;
use game::world::live::{self, CharacterId, Counting, Item, ItemId, Newcomer, RoomId, Slot, World};
use game::world::number::{ItemNumber, MonsterNumber};
use game::world::text::Text;

use crate::commands::hex;
use crate::movement::flag::{ACT_ISNPC, CLASS_PSI, CLASS_THIEF, PLR_BRUJAH, PLR_MASK, PLR_STEALTH};
use crate::places::{Lowest, Place, definitions_with, set_flags};

const ITEM_INVISIBLE: i64 = 1 << 5;

/// Rooms, characters and items count from 0. The words of flags are the server's own, and those of
/// the characters are in [`crate::movement::flag`].
#[derive(Clone, Debug, Default)]
pub struct Land {
    pub rooms: Vec<Room>,
    /// Each comes into its room after those before it.
    pub characters: Vec<Character>,
    /// Each comes to its place after those before it, and may be in one of them.
    pub items: Vec<Thing>,
}

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub flags: i64,
    pub night: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Character {
    pub room: Option<usize>,
    /// The words that mean them.
    pub words: Text,
    /// What others read.
    pub name: Text,
    pub body: i64,
    pub flags: i64,
    pub affected: i64,
    pub trust: i64,
    pub all_seeing: bool,
    pub invisible: i64,
    pub sees: i64,
    pub classes: i64,
    pub level: i64,
    pub position: i64,
    pub sex: i64,
    /// This is only a body, and one of those before is in it.
    pub shape_of: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub place: Place,
    pub invisible: bool,
    /// The words that mean it.
    pub words: Text,
    pub name: Text,
}

/// As a driver has it.
pub(crate) fn or_none(number: Option<usize>) -> i64 {
    number.map_or(-1, |number| number as i64)
}

/// As the driver has it in a request; nothing for nowhere.
pub(crate) fn request(place: Place) -> Option<String> {
    Some(match place {
        Place::Nowhere => return None,
        Place::Room(room) => format!("room {room}"),
        Place::Carried(who) => format!("carried {who}"),
        Place::Inside(item) => format!("inside {item}"),
        Place::Worn(who, slot) => format!("worn {who} {slot}"),
    })
}

impl Land {
    /// What a driver is asked for to have it.
    pub fn requests(&self) -> Vec<String> {
        let mut requests = vec!["new".to_string()];
        let mut ask = |request: String| requests.push(request);
        for room in &self.rooms {
            ask(format!("room {} {}", room.flags, i64::from(room.night)));
        }
        for (n, who) in self.characters.iter().enumerate() {
            let (words, name) = (hex(who.words.as_bytes()), hex(who.name.as_bytes()));
            ask(format!("character {} {words} {name}", or_none(who.room)));
            for (what, value) in [
                ("body", who.body),
                ("flags", who.flags),
                ("affected", who.affected),
                ("trust", who.trust),
                ("all_seeing", who.all_seeing.into()),
                ("invisible", who.invisible),
                ("sees", who.sees),
                ("classes", who.classes),
                ("sex", who.sex),
            ] {
                if value != 0 {
                    ask(format!("be {n} {what} {value}"));
                }
            }
            ask(format!("be {n} level {}", who.level));
            ask(format!("be {n} position {}", who.position));
            if who.body & ACT_ISNPC != 0 {
                ask(format!("be {n} kind 0"));
            }
            if let Some(behind) = who.shape_of {
                ask(format!("be {n} shape_of {behind}"));
            }
        }
        for (n, item) in self.items.iter().enumerate() {
            let (words, name) = (hex(item.words.as_bytes()), hex(item.name.as_bytes()));
            let flags = i64::from(item.invisible) * ITEM_INVISIBLE;
            ask(format!("item {flags} {words} {name}"));
            if let Some(place) = request(item.place) {
                ask(format!("put {n} {place}"));
            }
        }
        requests
    }
}

/// The same land in the world of `game`.
pub struct Ours<'a> {
    pub land: &'a Land,
    pub world: World,
    pub rooms: Vec<RoomId>,
    pub characters: Vec<CharacterId>,
    pub items: Vec<ItemId>,
}

impl<'a> Ours<'a> {
    pub fn new(land: &'a Land) -> Ours<'a> {
        // Each is of a kind of their own, for what nothing changes: the number, what it is like, and
        // the position, twice, before the sex.
        let kind = |(n, is): (usize, &Character)| {
            let (flags, level) = (is.body & !ACT_ISNPC, is.level);
            let (position, sex) = (is.position, is.sex);
            format!(
                "#{}\nbody~\na body~\nA body.\n~\n~\n{flags} 0 0 S\n{level} 20 10 1d1+4 1d2+0\n\
                 10 50\n{position} {position} {sex}\n",
                n + 1
            )
        };
        let kinds: String = land.characters.iter().enumerate().map(kind).collect();
        let world = World::new(definitions_with(&kinds));
        let ids: Vec<_> = world.rooms().map(|(id, _)| id).collect();
        assert!(land.rooms.len() <= ids.len(), "too many rooms");
        let mut ours = Ours {
            land,
            world,
            rooms: ids.into_iter().take(land.rooms.len()).collect(),
            characters: Vec::new(),
            items: Vec::new(),
        };
        for (id, room) in ours.rooms.iter().zip(&land.rooms) {
            ours.world.room_mut(*id).unwrap().flags = RoomFlags(room.flags);
        }
        for is in &land.characters {
            ours.enter_character(is);
        }
        for thing in &land.items {
            ours.enter_item(thing);
        }
        ours
    }

    fn enter_character(&mut self, is: &Character) {
        let world = &mut self.world;
        let kind = MonsterNumber(self.characters.len() as i32 + 1);
        let mut id = world.new_monster(kind, &mut Lowest).unwrap();
        if is.body & ACT_ISNPC == 0 {
            let (body, _) = world.remove_character(id).unwrap();
            let mut player = Newcomer::from(body);
            player.traits.flags = MonsterFlags(is.body.cast_unsigned());
            id = world.enter_player(player, Player::default());
        }
        let about = world.about_mut(id).unwrap();
        about.name = is.words.clone();
        about.short_description = is.name.clone();
        set_flags(world, id, AffectFlags(is.affected.cast_unsigned()));
        if let Some(room) = is.room {
            world.enter(id, self.rooms[room]).unwrap();
        }
        self.characters.push(id);
    }

    fn enter_item(&mut self, thing: &Thing) {
        let mut item = Item::new(ItemNumber::NONE);
        item.name = thing.words.clone();
        item.short_description = thing.name.clone();
        if thing.invisible {
            item.flags = ItemFlags::INVISIBLE;
        }
        let id = self.world.enter_item(item, Counting::Changes);
        if let Some(place) = self.place(thing.place) {
            self.world.put(id, place).unwrap();
        }
        self.items.push(id);
    }

    pub fn place(&self, place: Place) -> Option<live::Place> {
        Some(match place {
            Place::Nowhere => return None,
            Place::Room(room) => live::Place::Room(self.rooms[room]),
            Place::Carried(who) => live::Place::Carried(self.characters[who]),
            Place::Worn(who, slot) => {
                live::Place::Worn(self.characters[who], Slot::from_number(slot).unwrap())
            }
            Place::Inside(item) => live::Place::Inside(self.items[item]),
        })
    }

    /// Which of the land it is.
    pub fn number(&self, who: CharacterId) -> usize {
        self.characters.iter().position(|id| *id == who).unwrap()
    }

    /// What was asked of them.
    pub fn about(&self, who: CharacterId) -> &Character {
        &self.land.characters[self.number(who)]
    }

    pub fn item_number(&self, item: ItemId) -> usize {
        self.items.iter().position(|id| *id == item).unwrap()
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn rank(&self, who: CharacterId) -> Rank {
        let who = self.about(who);
        Rank {
            trust: who.trust as i32,
            sees_everybody: who.all_seeing,
            unseen_below: who.invisible as i32,
            sees_unseen: who.sees as i32,
            masked: who.flags & PLR_MASK != 0,
            stealthy: who.flags & PLR_STEALTH != 0,
            brujah: who.flags & PLR_BRUJAH != 0,
            pure_thief: who.classes == CLASS_THIEF,
            pure_psionicist: who.classes == CLASS_PSI,
        }
    }

    fn night(&self, room: RoomId) -> bool {
        let room = self.rooms.iter().position(|id| *id == room);
        room.is_some_and(|room| self.land.rooms[room].night)
    }
}

impl Bodies for Ours<'_> {
    fn behind(&self, body: CharacterId) -> CharacterId {
        let mut who = self.number(body);
        while let Some(behind) = self.land.characters[who].shape_of {
            who = behind;
        }
        self.characters[who]
    }
}
