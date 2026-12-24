//! A small land that a test makes: rooms, and who and what is in them. It is laid out in the C++ server
//! (`drive/land.h`) and in the world of `game`, where the two are then asked the same.

use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Lasts};
use game::find::unseen::Bodies;
use game::sight::{Rank, View};
use game::world::code::Coded;
use game::world::flags::{
    AffectFlags, DoorFlags, ItemFlags, MonsterFlags, MoreAffectFlags, RoomFlags,
};
use game::world::live::player::Player;
use game::world::live::{self, CharacterId, Item, ItemId, Newcomer, RoomId, Slot};
use game::world::live::{Things, World};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{self, Extra};
use game::world::text::Text;

use crate::commands::hex;
use crate::movement::flag::{ACT_ISNPC, CLASS_PSI, CLASS_THIEF, PLR_BRUJAH, PLR_MASK, PLR_STEALTH};
use crate::places::{Lowest, Place, give, set_flags};
use crate::session::login;
use crate::world::{NOW, small};

const ITEM_INVISIBLE: i64 = 1 << 5;

/// Behind the two that a driver may give something of its own.
const FIRST_KIND: usize = 2;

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
    pub name: Text,
    pub description: Text,
    pub sector: i64,
    pub exits: Vec<(Direction, Exit)>,
    pub extras: Vec<Extra>,
    /// It has a zone of its own, which was swept. The others share one.
    pub is_swept: bool,
}

impl Room {
    /// The zone of this one, which is at this place among the rooms.
    pub fn zone(&self, place: usize) -> usize {
        if self.is_swept { 1 + place } else { 0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Exit {
    /// The first room of the land has number 1.
    pub to: i64,
    pub flags: i64,
    pub keyword: Text,
    pub description: Text,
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
    /// This is a monster of the same kind as an earlier one, and has the same level, body, sex,
    /// alignment, hit points and positions. All others are of a kind of their own.
    pub like: Option<usize>,
    /// How a monster is described where it stands. A player is not.
    pub long: Text,
    pub description: Text,
    pub title: Text,
    /// The position in which a monster is as it is described.
    pub at_rest: i64,
    pub alignment: i64,
    /// None is some, and enough for every position. Then there is no most, either.
    pub hit_points: Option<i32>,
    pub most_hit_points: i64,
    /// The second word of what they are affected by.
    pub more: i64,
    /// Skills and spells that last, by their numbers.
    pub under: Vec<i16>,
    /// The kind of their attack.
    pub attack: i64,
    pub search: u8,
    /// Those whom they ride, and fight.
    pub mount: Option<usize>,
    pub opponent: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub place: Place,
    pub invisible: bool,
    /// The words that mean it.
    pub words: Text,
    pub name: Text,
    /// What it gives to who wears it, up to five times: which `APPLY_`, and how much or which flags.
    pub effects: Vec<(i64, i64)>,
    /// Besides [`Thing::invisible`].
    pub flags: i64,
    pub kind: i64,
    pub level: i64,
    pub values: [i32; 4],
    /// Where it lies.
    pub description: Text,
    /// What is written on it.
    pub action: Text,
    pub extras: Vec<Extra>,
}

impl Default for Thing {
    fn default() -> Thing {
        Thing {
            place: Place::Room(0),
            invisible: false,
            words: Text::default(),
            name: Text::default(),
            flags: 0,
            kind: 0,
            level: 0,
            values: [0; 4],
            description: Text::default(),
            action: Text::default(),
            extras: Vec::new(),
            effects: Vec::new(),
        }
    }
}

/// As a driver has it.
pub(crate) fn or_none(number: Option<usize>) -> i64 {
    number.map_or(-1, |number| number as i64)
}

impl Land {
    /// What a driver is asked for to have it.
    pub fn requests(&self) -> Vec<String> {
        let mut requests = vec!["new".to_string()];
        let mut ask = |request: String| requests.push(request);
        let extra = |kind: &str, n: usize, is: &Extra| {
            let [words, text] = [&is.keywords, &is.description].map(|text| hex(text.as_bytes()));
            format!("extra {kind} {n} {words} {text}")
        };
        for (n, room) in self.rooms.iter().enumerate() {
            ask(format!("room {} {}", room.flags, i64::from(room.night)));
            let [name, text] = [&room.name, &room.description].map(|text| hex(text.as_bytes()));
            ask(format!("shown {n} {} {name} {text}", room.sector));
            for (direction, exit) in &room.exits {
                let texts = [&exit.keyword, &exit.description];
                let [door, text] = texts.map(|text| hex(text.as_bytes()));
                let (to, flags) = (exit.to, exit.flags);
                ask(format!(
                    "exit {n} {} {to} {flags} {door} {text}",
                    direction.number()
                ));
            }
            for is in &room.extras {
                ask(extra("room", n, is));
            }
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
                ("alignment", who.alignment),
                ("more", who.more),
                ("attack", who.attack),
                ("searching", who.search.into()),
            ] {
                if value != 0 {
                    ask(format!("be {n} {what} {value}"));
                }
            }
            if let Some(hit_points) = who.hit_points {
                ask(format!("be {n} hit_points {hit_points}"));
                ask(format!("be {n} most_hit_points {}", who.most_hit_points));
            }
            ask(format!("be {n} level {}", who.level));
            ask(format!("be {n} position {}", who.position));
            ask(format!("be {n} default {}", who.at_rest));
            if who.body & ACT_ISNPC != 0 {
                ask(format!(
                    "be {n} kind {}",
                    FIRST_KIND + who.like.unwrap_or(n)
                ));
            }
            if let Some(behind) = who.shape_of {
                ask(format!("be {n} shape_of {behind}"));
            }
            for of in &who.under {
                ask(format!("be {n} under {of}"));
            }
            for (which, text) in [
                ("description", &who.description),
                ("long", &who.long),
                ("title", &who.title),
            ] {
                // A monster has all three, and be they empty.
                if who.body & ACT_ISNPC != 0 || !text.as_bytes().is_empty() {
                    ask(format!("called {n} {which} {}", hex(text.as_bytes())));
                }
            }
        }
        for (n, who) in self.characters.iter().enumerate() {
            for (what, other) in [("riding", who.mount), ("fighting", who.opponent)] {
                if let Some(other) = other {
                    ask(format!("be {n} {what} {other}"));
                }
            }
        }
        for (n, item) in self.items.iter().enumerate() {
            let (words, name) = (hex(item.words.as_bytes()), hex(item.name.as_bytes()));
            let flags = item.flags | (i64::from(item.invisible) * ITEM_INVISIBLE);
            ask(format!("item {flags} {words} {name}"));
            for (on, by) in &item.effects {
                ask(format!("gives {n} {on} {by}"));
            }
            let texts = [&item.description, &item.action].map(|text| hex(text.as_bytes()));
            let ([a, b, c, d], [text, action]) = (item.values, texts);
            let (kind, level) = (item.kind, item.level);
            ask(format!(
                "like {n} {kind} {level} {a} {b} {c} {d} {text} {action}"
            ));
            for is in &item.extras {
                ask(extra("item", n, is));
            }
            ask(format!("put {n} {}", item.place));
        }
        // Whoever is there already has not woken it.
        for (n, _) in self.rooms.iter().enumerate().filter(|(_, is)| is.is_swept) {
            ask(format!("swept {n}"));
        }
        requests
    }
}

/// A spell or a skill that does nothing but last.
fn lasting(of: i16) -> Effect {
    Effect {
        of,
        left: 1,
        change: Change::default(),
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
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
            let (position, at_rest, sex) = (is.position, is.at_rest, is.sex);
            let (alignment, more) = (
                is.alignment,
                is.hit_points.map_or(4, |some| some.max(1) - 1),
            );
            format!(
                "#{}\nbody~\na body~\nA body.\n~\n~\n{flags} 0 {alignment} S\n\
                 {level} 20 10 1d1+{more} 1d2+0\n10 50\n{position} {at_rest} {sex}\n",
                n + 1
            )
        };
        let kinds: String = land.characters.iter().enumerate().map(kind).collect();
        let world = World::new(small(&kinds));
        let ids: Vec<_> = world.rooms().map(|(id, _)| id).collect();
        assert!(land.rooms.len() <= ids.len(), "too many rooms");
        let mut ours = Ours {
            land,
            world,
            rooms: ids.into_iter().take(land.rooms.len()).collect(),
            characters: Vec::new(),
            items: Vec::new(),
        };
        for (n, (id, is)) in ours.rooms.iter().zip(&land.rooms).enumerate() {
            let room = ours.world.room_mut(*id).unwrap();
            room.zone = ZoneNumber(is.zone(n) as u16);
            room.flags = RoomFlags(is.flags);
            room.name = is.name.clone();
            room.description = is.description.clone();
            room.sector = Coded::from_number(is.sector as i8);
            room.extras = is.extras.clone();
            for (direction, exit) in &is.exits {
                room.exits[*direction] = Some(template::Exit {
                    description: exit.description.clone(),
                    keyword: exit.keyword.clone(),
                    flags: DoorFlags(exit.flags as i16),
                    key: ItemNumber::NONE,
                    to: RoomNumber(exit.to),
                });
            }
        }
        for is in &land.characters {
            ours.enter_character(is);
        }
        for (n, is) in land.characters.iter().enumerate() {
            if let Some(mount) = is.mount {
                let [rider, mount] = [n, mount].map(|n| ours.characters[n]);
                ours.world.ride(rider, mount).unwrap();
            }
        }
        for thing in &land.items {
            ours.enter_item(thing);
        }
        ours
    }

    fn enter_character(&mut self, is: &Character) {
        let world = &mut self.world;
        let kind = is.like.unwrap_or(self.characters.len());
        let kind = MonsterNumber(kind as i32 + 1);
        let mut id = world.new_monster(kind, NOW, &mut Lowest).unwrap();
        if is.body & ACT_ISNPC == 0 {
            let things = Things::Go;
            let (body, _) = world.extract_character(id, things).unwrap();
            let mut player = Newcomer::from(body);
            player.traits.flags = MonsterFlags(is.body.cast_unsigned());
            id = world.enter_player(login(is.words.as_bytes()), player, Player::default());
        } else {
            assert!(world.name_monster(id, is.words.clone()));
        }
        let about = world.about_mut(id).unwrap();
        about.short_description = is.name.clone();
        about.long_description = is.long.clone();
        about.description = is.description.clone();
        set_flags(world, id, AffectFlags::default());
        if let Some(room) = is.room {
            // Nobody has a flag yet, so nothing comes of it.
            let _ = world.enter(id, self.rooms[room]).unwrap();
        }
        set_flags(world, id, AffectFlags(is.affected.cast_unsigned()));
        let mut effects = world.effects_mut(id).unwrap();
        effects.set(Flags::more(MoreAffectFlags(is.more.cast_unsigned())));
        for of in &is.under {
            effects.begin(lasting(*of));
        }
        if let Some(hit_points @ ..1) = is.hit_points {
            // Nobody comes like that, and here nobody buries them.
            let _ = world.hurt(id, 1 - hit_points);
        }
        let life = world.character(id).unwrap().life();
        assert_eq!(life.hit_points(), is.hit_points.unwrap_or(5), "{is:?}");
        assert_eq!(i64::from(life.position().number()), is.position, "{is:?}");
        self.characters.push(id);
    }

    fn enter_item(&mut self, thing: &Thing) {
        let mut item = Item::new(ItemNumber::NONE);
        item.name = thing.words.clone();
        item.short_description = thing.name.clone();
        item.description = thing.description.clone();
        item.action_description = thing.action.clone();
        item.extras = thing.extras.clone();
        item.kind = Coded::from_number(thing.kind as i8);
        (item.level, item.values) = (thing.level, thing.values);
        item.flags = ItemFlags(thing.flags.cast_unsigned());
        if thing.invisible {
            item.flags = item.flags.with(ItemFlags::INVISIBLE);
        }
        give(&mut item, &thing.effects);
        let place = self.place(thing.place);
        let id = self.world.add_item(item, place);
        self.items.push(id.unwrap());
    }

    pub fn place(&self, place: Place) -> live::Place {
        match place {
            Place::Room(room) => live::Place::Room(self.rooms[room]),
            Place::Carried(who) => live::Place::Carried(self.characters[who]),
            Place::Worn(who, slot) => {
                live::Place::Worn(self.characters[who], Slot::from_number(slot).unwrap())
            }
            Place::Inside(item) => live::Place::Inside(self.items[item]),
        }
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
