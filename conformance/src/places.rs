//! Who and what is where, in the C++ server (`drive/places.c`) and in `game::world::live`: what a test
//! has happen, and all that there is after it, from both ends.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use game::effects::change::{Change, Flags};
use game::effects::lasting::{self, Lasts};
use game::random::Random;
use game::world::code::{Coded, ItemKind};
use game::world::flags::{AffectFlags, ItemFlags, RoomFlags, WearFlags};
use game::world::live::money::{CannotHeap, CannotPay, Coins, Money, Outside, Purse};
use game::world::live::player::Player;
use game::world::live::{self, CannotFollow, CannotMount, CannotPut, Down, Slot, World};
use game::world::live::{CharacterId, ItemId, RoomId, Things, Unbound};
use game::world::making;
use game::world::number::{ItemNumber, MonsterNumber, ZoneNumber};
use game::world::template::{Definitions, Effect, ItemTemplate};
use game::world::text::Text;
use rules::position::Position;
use serde_json::Value;

use crate::session::login;
use crate::world::{NOW, body, room_number, small};

// structs.h
pub const LIGHT: i64 = 1; // ITEM_LIGHT
pub const WEAPON: i64 = 5; // ITEM_WEAPON
pub const WORN: i64 = 11; // ITEM_WORN
pub const CONTAINER: i64 = 15; // ITEM_CONTAINER
pub const HITNDAM: i64 = 40; // APPLY_HITNDAM
pub const ARMOR_CLASS: i64 = 17; // APPLY_AC
pub const FLAGS: i64 = 29; // APPLY_SPELL
pub const GROUP: i64 = 1 << 8; // AFF_GROUP
pub const CONTINUAL_DARK: i64 = 1 << 28; // AFF_CONTINUAL_DARK
pub const CONTINUAL_LIGHT: i64 = 1 << 31; // AFF_CONTINUAL_LIGHT
pub const SLOT_LIGHT: usize = 0; // WEAR_LIGHT
pub const SLOT_HEAD: usize = 6; // WEAR_HEAD
pub const SLOT_WIELD: usize = 16; // WIELD

/// Rooms count from 0, characters and items in the order in which they came.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Room(usize),
    Carried(usize),
    Worn(usize, usize),
    Inside(usize),
}

/// What the driver is asked for; the head of `drive/places.c` says which function does it.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Character {
        monster: bool,
        room: Option<usize>,
    },
    Item(Item, Place),
    Flags(usize, i64),
    /// A player is a god now, who may have more gold than a mortal, and gives it without losing any.
    God(usize),
    Go(usize, Option<usize>),
    Put(usize, Place),
    Weigh(usize, i64),
    Used(usize),
    Dissolve(usize),
    Drop(usize, usize),
    /// A monster. The corpse is the next item.
    Dies(usize),
    Gone(usize),
    Follow(usize, usize),
    Stop(usize),
    Mount(usize, usize),
    Dismount(usize),
    /// Off the mount, and they sit there.
    Falls(usize),
    /// They sit where they are, in the saddle or not.
    Down(usize),
    Up(usize),
    /// Some go together from now on, one after the other, until all have come. Only the C++ server does
    /// this in two steps: in Rust it is one function, `game::movement::together`.
    SetOut,
    HaveCome,
    /// Somebody gets so much gold from a program, or loses it.
    Gold(usize, i32),
    /// The first gives so many coins to the second, who may be the same.
    Gives(usize, usize, u32),
    /// The pile is the next item.
    Drops(usize, u32),
    /// A pile that lies in the same room.
    Gets(usize, usize),
    /// A player puts so much into the bank, or takes it out if it is below 0.
    Banks(usize, i32),
    /// Somebody splits so many coins with their group.
    Splits(usize, u32),
}

/// An item to make.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub weight: i64,
    pub kind: i64,
    /// How long it burns, if it is a light.
    pub burns: i64,
    /// Up to five: which one, and by how much or with which flags.
    pub effects: Vec<(i64, i64)>,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Place::Room(room) => write!(f, "room {room}"),
            Place::Carried(who) => write!(f, "carried {who}"),
            Place::Worn(who, slot) => write!(f, "worn {who} {slot}"),
            Place::Inside(item) => write!(f, "inside {item}"),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let number = |room: Option<usize>| room.map_or(-1, |room| room as i64);
        match *self {
            Step::Character { monster, room } => {
                write!(f, "character {} {}", i32::from(monster), number(room))
            }
            Step::Item(ref item, place) => {
                let Item {
                    weight,
                    kind,
                    burns,
                    ..
                } = item;
                write!(f, "item {weight} {kind} {burns} {place}")?;
                let mut effects = item.effects.iter();
                effects.try_for_each(|(which, by)| write!(f, " {which} {by}"))
            }
            Step::Flags(who, flags) => write!(f, "flags {who} {flags}"),
            Step::God(who) => write!(f, "god {who}"),
            Step::Go(who, room) => write!(f, "go {who} {}", number(room)),
            Step::Put(what, place) => write!(f, "put {what} {place}"),
            Step::Weigh(what, by) => write!(f, "weigh {what} {by}"),
            Step::Used(what) => write!(f, "used {what}"),
            Step::Dissolve(what) => write!(f, "dissolve {what}"),
            Step::Drop(who, room) => write!(f, "drop {who} {room}"),
            Step::Dies(who) => write!(f, "dies {who}"),
            Step::Gone(who) => write!(f, "gone {who}"),
            Step::Follow(who, leader) => write!(f, "follow {who} {leader}"),
            Step::Stop(who) => write!(f, "stop {who}"),
            Step::Mount(who, mount) => write!(f, "mount {who} {mount}"),
            Step::Dismount(who) => write!(f, "dismount {who}"),
            Step::Falls(who) => write!(f, "falls {who}"),
            Step::Down(who) => write!(f, "down {who}"),
            Step::Up(who) => write!(f, "up {who}"),
            Step::SetOut => write!(f, "out"),
            Step::HaveCome => write!(f, "come"),
            Step::Gold(who, by) => write!(f, "gold {who} {by}"),
            Step::Gives(who, whom, coins) => write!(f, "gives {who} {whom} {coins}"),
            Step::Drops(who, coins) => write!(f, "drops {who} {coins}"),
            Step::Gets(who, pile) => write!(f, "gets {who} {pile}"),
            Step::Banks(who, by) => write!(f, "banks {who} {by}"),
            Step::Splits(who, coins) => write!(f, "splits {who} {coins}"),
        }
    }
}

/// All there is. Each list is in the server's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub rooms: Vec<RoomSeen>,
    pub characters: BTreeMap<usize, CharacterSeen>,
    pub items: BTreeMap<usize, ItemSeen>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomSeen {
    pub people: Vec<usize>,
    pub items: Vec<usize>,
    /// `IS_DARK`: whoever is there is not seen.
    pub dark: bool,
    /// `IS_LIGHT`: what lies there is seen. In a room that is always dark, both hold by day.
    pub bright: bool,
    /// `is_empty`: no player is in its zone. Every second room is in the same one.
    pub empty: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterSeen {
    pub room: Option<usize>,
    pub carried: Vec<usize>,
    /// By slot.
    pub worn: BTreeMap<usize, usize>,
    /// Of what is carried, not of what is worn.
    pub weight: i64,
    pub count: i64,
    pub leader: Option<usize>,
    pub followers: Vec<usize>,
    pub mount: Option<usize>,
    pub rider: Option<usize>,
    pub flags: i64,
    pub armor: i64,
    pub hitroll: i64,
    pub position: i64,
    /// Gold.
    pub in_hand: i64,
    pub in_bank: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemSeen {
    pub place: Place,
    /// The room that it is in, over whatever and whoever has it.
    pub around: Option<usize>,
    pub items: Vec<usize>,
    pub own_weight: i64,
    /// With all that is inside.
    pub weight: i64,
    /// The first place in the list that is free is 0.
    pub effects: Vec<(i64, i64)>,
    /// How much gold it is, if it is gold.
    pub coins: Option<i64>,
}

impl Seen {
    fn new(line: &str) -> Seen {
        let all: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        Seen {
            rooms: array(&all["rooms"]).iter().map(RoomSeen::new).collect(),
            characters: entries(&all["characters"], CharacterSeen::new),
            items: entries(&all["items"], ItemSeen::new),
        }
    }
}

impl RoomSeen {
    fn new(room: &Value) -> RoomSeen {
        RoomSeen {
            people: numbers(&room["people"]),
            items: numbers(&room["items"]),
            dark: room["dark"].as_bool().unwrap(),
            bright: room["bright"].as_bool().unwrap(),
            empty: room["empty"].as_bool().unwrap(),
        }
    }
}

impl CharacterSeen {
    fn new(character: &Value) -> CharacterSeen {
        let number = |name: &str| character[name].as_i64().unwrap();
        CharacterSeen {
            room: one(&character["room"]),
            carried: numbers(&character["carried"]),
            worn: pairs(&character["worn"])
                .into_iter()
                .map(|(slot, item)| (slot as usize, there(item)))
                .collect(),
            weight: number("weight"),
            count: number("count"),
            leader: one(&character["leader"]),
            followers: numbers(&character["followers"]),
            mount: one(&character["mount"]),
            rider: one(&character["rider"]),
            flags: number("flags"),
            armor: number("armor"),
            hitroll: number("hitroll"),
            position: number("position"),
            in_hand: number("in_hand"),
            in_bank: number("in_bank"),
        }
    }
}

impl ItemSeen {
    /// Panics if the item says that it is in two places, or in none.
    fn new(item: &Value) -> ItemSeen {
        let slot = one(&item["slot"]);
        let worn = one(&item["worn_by"]);
        assert_eq!(slot.is_some(), worn.is_some(), "a slot and nobody: {item}");
        let places: Vec<_> = [
            one(&item["room"]).map(Place::Room),
            one(&item["carried_by"]).map(Place::Carried),
            worn.map(|who| Place::Worn(who, slot.unwrap())),
            one(&item["inside"]).map(Place::Inside),
        ]
        .into_iter()
        .flatten()
        .collect();
        let [place] = places[..] else {
            panic!("in {places:?}: {item}");
        };
        ItemSeen {
            place,
            around: one(&item["around"]),
            items: numbers(&item["items"]),
            own_weight: item["own_weight"].as_i64().unwrap(),
            weight: item["weight"].as_i64().unwrap(),
            effects: without_the_last_empty(pairs(&item["effects"])),
            coins: item["coins"].as_i64().filter(|coins| *coins != -1),
        }
    }
}

pub(crate) fn effects_of(effects: &[Effect]) -> Vec<(i64, i64)> {
    without_the_last_empty(effects.iter().map(|e| (e.on.into(), e.by)).collect())
}

/// An item has room for five.
pub(crate) fn without_the_last_empty(mut effects: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    while effects.last() == Some(&(0, 0)) {
        effects.pop();
    }
    effects
}

fn array(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

/// Panics for a pointer to somebody or something that the server has freed.
fn there(number: i64) -> usize {
    usize::try_from(number).expect("somebody or something that is gone is still pointed to")
}

fn one(value: &Value) -> Option<usize> {
    let number = value.as_i64().unwrap();
    (number != -1).then(|| there(number))
}

fn numbers(value: &Value) -> Vec<usize> {
    let numbers = array(value).iter();
    numbers.map(|n| there(n.as_i64().unwrap())).collect()
}

fn pairs(value: &Value) -> Vec<(i64, i64)> {
    let pairs = array(value).iter();
    pairs
        .map(|pair| (pair[0].as_i64().unwrap(), pair[1].as_i64().unwrap()))
        .collect()
}

fn entries<T>(value: &Value, read: impl Fn(&Value) -> T) -> BTreeMap<usize, T> {
    let entries = value.as_object().unwrap().iter();
    entries
        .map(|(number, value)| (number.parse().unwrap(), read(value)))
        .collect()
}

/// The C++ server's own functions, in a process of their own.
pub struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    /// `program` is `drive/places.c`, built.
    pub fn new(program: &Path) -> Server {
        let mut process = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Server {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        }
    }

    /// Nobody and nothing, in new rooms: for each, whether it is always dark, and whether it is
    /// night there.
    pub fn begin(&mut self, rooms: &[(bool, bool)]) -> Seen {
        let flags = rooms
            .iter()
            .map(|&(dark, night)| format!(" {}", i32::from(dark) + 2 * i32::from(night)));
        self.ask(&format!("new{}", flags.collect::<String>()))
    }

    pub fn step(&mut self, step: &Step) -> Seen {
        self.ask(&step.to_string())
    }

    /// Somebody takes their group to the astral plane, which is this room. The server ends if that
    /// takes longer than ten seconds.
    pub fn astral(&mut self, who: usize, room: usize) -> Seen {
        self.ask(&format!("astral {who} {room}"))
    }

    /// One synthetic monster, with one thing. This request is the last in the scene.
    pub fn corpse_names(&mut self, who: usize, race: i16, present: bool) -> Value {
        let line = self.line(&format!("names {who} {race} {}", u8::from(present)));
        serde_json::from_str(&line).unwrap()
    }

    fn ask(&mut self, request: &str) -> Seen {
        Seen::new(&self.line(request))
    }

    fn line(&mut self, request: &str) -> String {
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 {
            let status = self.process.wait().unwrap();
            panic!("the server ended with {status} at {request}");
        }
        line
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The same in Rust: a `World` with these rooms, characters and items.
pub struct Ours {
    pub world: World,
    /// Each with whether it is night there.
    rooms: Vec<(RoomId, bool)>,
    /// Those who are there.
    pub characters: BTreeMap<usize, CharacterId>,
    pub items: BTreeMap<usize, ItemId>,
    /// How many ever came.
    came: (usize, usize),
}

/// Whether the step makes sense, which the C++ functions leave to their callers: `do_put`,
/// `circle_follow`, `wear` and `do_mount`. `World` has to refuse those steps that do not.
pub fn makes_sense(seen: &Seen, step: &Step) -> bool {
    match *step {
        Step::Put(what, Place::Inside(container)) => {
            let around = std::iter::successors(Some(container), |c| match seen.items[c].place {
                Place::Inside(next) => Some(next),
                _ => None,
            });
            !around.into_iter().any(|c| c == what)
        }
        Step::Put(what, Place::Worn(who, slot)) => {
            let worn = seen.characters[&who].worn.get(&slot);
            worn.is_none_or(|i| *i == what)
        }
        Step::Item(_, Place::Worn(who, slot)) => !seen.characters[&who].worn.contains_key(&slot),
        Step::Follow(who, leader) => {
            let mut up = std::iter::successors(Some(leader), |w| seen.characters[w].leader);
            !up.any(|w| w == who)
        }
        Step::Mount(who, mount) => {
            let mut up = std::iter::successors(Some(mount), |w| seen.characters[w].mount);
            let free = seen.characters[&who].mount.is_none();
            let beside = seen.characters[&who].room == seen.characters[&mount].room;
            free && beside && seen.characters[&mount].rider.is_none() && !up.any(|w| w == who)
        }
        // Whoever has less than what a program takes loses all in the C++ server.
        Step::Gold(who, by) => seen.characters[&who].in_hand + i64::from(by) >= 0,
        Step::Gives(who, _, coins) | Step::Drops(who, coins) | Step::Splits(who, coins) => {
            seen.characters[&who].in_hand >= coins.into()
        }
        Step::Banks(who, by) => {
            let is = &seen.characters[&who];
            is.in_hand >= by.into() && is.in_bank + i64::from(by) >= 0
        }
        _ => true,
    }
}

/// `World` does not do the step, which changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Put(CannotPut),
    Follow(CannotFollow),
    Mount(CannotMount),
    Pay(CannotPay),
}

pub const MONSTER: MonsterNumber = MonsterNumber(1);

/// The small world, with one kind of monster to use.
pub fn definitions() -> &'static Definitions {
    static DEFINITIONS: OnceLock<Definitions> = OnceLock::new();
    DEFINITIONS.get_or_init(|| small(&body(1)))
}

/// Always the lowest number.
pub struct Lowest;

impl Random for Lowest {
    fn number(&mut self, from: i32, _: i32) -> i32 {
        from
    }

    fn dice(&mut self, count: i32, _: i32) -> i32 {
        count
    }

    fn number_range(&mut self, from: i32, _: i32) -> i32 {
        from
    }
}

/// An item with nothing but a number, as of a kind about which its file says nothing.
pub fn blank(number: ItemNumber) -> live::Item {
    let kind = ItemTemplate {
        number,
        name: Text::default(),
        index_name: Text::default(),
        short_description: Text::default(),
        description: Text::default(),
        action_description: Text::default(),
        kind: Coded::from_number(0),
        flags: ItemFlags::default(),
        wear: WearFlags::default(),
        values: [0; 4],
        weight: 0,
        cost: 0,
        rent: 0,
        level: 0,
        durability: 0,
        encumbrance: 0,
        effects: Vec::new(),
        extras: Vec::new(),
    };
    making::exact_item(&kind, &mut Lowest)
}

/// Of an effect that [`bind`] gives somebody. No other one has it.
pub(crate) const NO_SKILL: i16 = -1;

/// They have just these flags, whatever gives them others.
pub(crate) fn set_flags(world: &mut World, who: CharacterId, flags: AffectFlags) {
    let mut effects = world.effects_mut(who).expect("somebody");
    effects.end_all_of(NO_SKILL);
    effects.clear(Flags::affected(AffectFlags(u64::MAX)));
    let (flags, bonds) = Unbound::split(Flags::affected(flags));
    effects.set(flags);
    bind(world, who, bonds);
}

/// For a scene that charms nobody and puts nobody into a group.
pub(crate) fn unbound(flags: Flags) -> Unbound {
    let (flags, bonds) = Unbound::split(flags);
    assert_eq!(bonds, AffectFlags::default(), "see `bind`");
    flags
}

/// They ride as a scene begins, in the position that it gives them, which need not be the saddle.
pub(crate) fn seat(world: &mut World, rider: CharacterId, mount: CharacterId) {
    let position = |world: &World| world.character(rider).expect("a rider").life().position();
    let before = position(world);
    world.ride(rider, mount).unwrap();
    if let Some(known) = before.known() {
        world.take_position(rider, known);
    }
    assert_eq!(position(world), before, "nobody gets on a mount like that");
}

/// They are charmed or in a group if these flags say so, whomever they follow: the second half of
/// [`Unbound::split`]. The C++ server can have anybody like that, so an effect of
/// [no skill](NO_SKILL) does it here.
pub(crate) fn bind(world: &mut World, who: CharacterId, bonds: AffectFlags) {
    let mut effects = world.effects_mut(who).expect("somebody");
    let both = [AffectFlags::CHARM, AffectFlags::GROUP].into_iter();
    for bond in both.filter(|bond| bonds.has(*bond)) {
        effects.begin(lasting::Effect {
            of: NO_SKILL,
            left: 1,
            change: Change {
                on: 0,
                by: 0,
                flags: bond.0.cast_signed(),
            },
            lasts: Lasts::Hours,
            bonus: 0,
            caster: None,
        });
    }
}

/// The item has these effects from its first place on.
pub(crate) fn give(item: &mut live::Item, effects: &[(i64, i64)]) {
    for (new, (on, by)) in item.effects.iter_mut().zip(effects) {
        let on = i16::try_from(*on).unwrap();
        *new = Effect { on, by: *by };
    }
}

impl Ours {
    pub fn begin(rooms: &[(bool, bool)]) -> Ours {
        let mut world = World::new(definitions().clone());
        let rooms = rooms
            .iter()
            .enumerate()
            .map(|(room, &(always_dark, night))| {
                let id = world.find_room(room_number(room)).unwrap();
                let flags = if always_dark {
                    RoomFlags::DARK
                } else {
                    RoomFlags::default()
                };
                let is = world.room_mut(id).unwrap();
                is.flags = flags;
                is.zone = ZoneNumber(room as u16 % 2);
                (id, night)
            });
        Ours {
            rooms: rooms.collect(),
            world,
            characters: BTreeMap::new(),
            items: BTreeMap::new(),
            came: (0, 0),
        }
    }

    fn place(&self, place: Place) -> live::Place {
        match place {
            Place::Room(room) => live::Place::Room(self.rooms[room].0),
            Place::Carried(who) => live::Place::Carried(self.characters[&who]),
            Place::Worn(who, slot) => {
                let slot = Slot::from_number(slot).expect("a slot");
                live::Place::Worn(self.characters[&who], slot)
            }
            Place::Inside(item) => live::Place::Inside(self.items[&item]),
        }
    }

    pub fn step(&mut self, step: &Step) -> Result<(), Refused> {
        let who = |who: usize| self.characters[&who];
        match *step {
            Step::Character { monster, room } => {
                let mut new = self.world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
                if !monster {
                    let things = Things::Go;
                    let (body, _) = self.world.extract_character(new, things).unwrap();
                    let body = body.with(Money::default());
                    new = self
                        .world
                        .enter_player(login("Zorbane"), body, Player::default());
                }
                // The kind of monster has some gold.
                let has = self.world.money(new).unwrap().in_hand();
                self.pay(Purse::Hand(new), Purse::Outside(Outside::New), has)?;
                set_flags(&mut self.world, new, AffectFlags::default());
                if let Some(room) = room {
                    let _ = self.world.enter(new, self.rooms[room].0).unwrap();
                }
                self.characters.insert(self.came.0, new);
                self.came.0 += 1;
            }
            Step::Item(ref item, place) => {
                let mut new = blank(ItemNumber::NONE);
                new.weight = i32::try_from(item.weight).unwrap().into();
                new.kind = Coded::from_number(i8::try_from(item.kind).unwrap());
                new.values[2] = i32::try_from(item.burns).unwrap();
                give(&mut new, &item.effects);
                let new = (self.world).add_item(new, self.place(place));
                self.item_came(new.map_err(Refused::Put)?);
            }
            Step::Flags(one, flags) => {
                let flags = AffectFlags(flags.cast_unsigned());
                set_flags(&mut self.world, who(one), flags);
            }
            // How much a mortal may have is no rule of the `World` yet.
            Step::God(_) => {}
            Step::Go(one, room) => {
                let one = who(one);
                let before = self.world.room_of(one);
                let left = match room {
                    Some(room) => self.world.enter(one, self.rooms[room].0).unwrap().from,
                    None => self.world.leave(one),
                };
                assert_eq!(left, before);
            }
            Step::Put(what, place) => {
                let what = self.items[&what];
                let before = self.world.place(what);
                let left = self.world.put(what, self.place(place));
                assert_eq!(Some(left.map_err(Refused::Put)?), before);
            }
            Step::Weigh(what, by) => {
                let item = self.world.item_mut(self.items[&what]).unwrap();
                item.weight = (item.weight() + i32::try_from(by).unwrap()).into();
            }
            Step::Used(what) => self.used(self.items[&what]),
            // What is in it goes to where it is, or falls at the feet of whoever carries it.
            Step::Dissolve(what) => {
                let what = self.items[&what];
                let around = match self.world.place(what) {
                    Some(live::Place::Carried(who)) => {
                        self.world.room_of(who).map(live::Place::Room)
                    }
                    place => place,
                };
                let inside: Vec<_> = self.world.items_in(live::Place::Inside(what)).collect();
                for item in inside {
                    let around = around.expect("a place for what was in it");
                    self.world.put(item, around).map_err(Refused::Put)?;
                }
                self.used(what);
            }
            Step::Drop(one, room) => {
                for item in self.world.belongings(who(one)) {
                    let floor = live::Place::Room(self.rooms[room].0);
                    self.world.put(item, floor).map_err(Refused::Put)?;
                }
            }
            Step::Dies(one) => {
                let id = self.characters.remove(&one).unwrap();
                let death = self.world.kill(id).expect("they lived").unrewarded();
                let mut corpse = blank(ItemNumber::NONE);
                corpse.kind = ItemKind::Container.into();
                let buried = self.world.bury(death, corpse, &mut Lowest);
                let buried = buried.expect("they were there");
                let corpse = buried.corpse.expect("a room to die in");
                self.nobody_is_with_them(&buried.followers, buried.rider);
                self.item_came(corpse);
                let inside = live::Place::Inside(corpse);
                let is_new = |item: &ItemId| !self.items.values().any(|known| known == item);
                let coins = self.world.items_in(inside).find(is_new);
                coins.into_iter().for_each(|coins| self.item_came(coins));
            }
            Step::Gone(one) => {
                self.gone(one, Things::Go);
                self.forget_what_is_gone();
            }
            Step::Follow(one, leader) => {
                let (one, leader) = (who(one), who(leader));
                self.world.follow(one, leader).map_err(Refused::Follow)?;
            }
            Step::Stop(one) => {
                self.world.stop_following(who(one));
            }
            Step::Mount(one, mount) => {
                let (one, mount) = (who(one), who(mount));
                self.world.ride(one, mount).map_err(Refused::Mount)?;
            }
            Step::Dismount(one) => {
                self.world.dismount(who(one), Position::Standing);
            }
            Step::Falls(one) => {
                self.world.dismount(who(one), Position::Sitting);
            }
            Step::Down(one) => assert!(self.world.goes_down(who(one), Down::Sitting)),
            Step::Up(one) => self.world.get_up(who(one)),
            Step::SetOut | Step::HaveCome => panic!("game::movement::together is for this"),
            Step::Gold(one, by) => {
                let (hand, outside) = (Purse::Hand(who(one)), Purse::Outside(Outside::New));
                let (from, to) = if by < 0 {
                    (hand, outside)
                } else {
                    (outside, hand)
                };
                self.pay(from, to, by.unsigned_abs())?;
            }
            Step::Gives(one, other, coins) => {
                self.pay(Purse::Hand(who(one)), Purse::Hand(who(other)), coins)?;
            }
            Step::Drops(one, coins) => {
                let floor = self.world.room_of(who(one)).expect("a room to drop it in");
                let coins = Coins::new(coins).expect("something to drop");
                let from = Purse::Hand(who(one));
                let floor = live::Place::Room(floor);
                let pile = self.world.new_pile(from, coins, floor, &mut Lowest);
                self.item_came(pile.map_err(|cannot| match cannot {
                    CannotHeap::Pay(cannot) => Refused::Pay(cannot),
                    CannotHeap::Put(cannot) => Refused::Put(cannot),
                })?);
            }
            Step::Gets(one, pile) => {
                let pile = self.items[&pile];
                let gathered = self.world.gather(pile, who(one));
                gathered.map_err(Refused::Pay)?;
                self.items.retain(|_, item| *item != pile);
            }
            Step::Banks(one, by) => {
                let (hand, bank) = (Purse::Hand(who(one)), Purse::Bank(who(one)));
                let (from, to) = if by < 0 { (bank, hand) } else { (hand, bank) };
                self.pay(from, to, by.unsigned_abs())?;
            }
            Step::Splits(one, coins) => {
                let (world, one) = (&self.world, who(one));
                let leader = world.leader(one).unwrap_or(one);
                let around = |other: &CharacterId| {
                    let flags = world.flags_of(*other).unwrap().affected;
                    *other != one
                        && flags.has(AffectFlags::GROUP)
                        && world.room_of(*other) == world.room_of(one)
                };
                let group = std::iter::once(leader).chain(world.followers(leader));
                let others: Vec<_> = group.filter(around).collect();
                let split = self.world.split(one, &others, &[], coins);
                split.map_err(Refused::Pay)?;
            }
        }
        Ok(())
    }

    fn pay(&mut self, from: Purse, to: Purse, coins: u32) -> Result<(), Refused> {
        self.world.pay(from, to, coins).map_err(Refused::Pay)
    }

    fn item_came(&mut self, item: ItemId) {
        self.items.insert(self.came.1, item);
        self.came.1 += 1;
    }

    fn gone(&mut self, one: usize, things: Things) {
        let who = self.characters.remove(&one).unwrap();
        let (_, left) = self.world.extract_unsaved(who, things).unwrap();
        self.nobody_is_with_them(&left.followers, left.rider);
    }

    /// Somebody has gone, and those who followed or rode them do so no more.
    fn nobody_is_with_them(&self, followers: &[CharacterId], rider: Option<CharacterId>) {
        for follower in followers {
            assert_eq!(self.world.leader(*follower), None);
        }
        assert_eq!(rider.and_then(|rider| self.world.mount(rider)), None);
    }

    /// The item is gone, and all that is in it.
    fn used(&mut self, what: ItemId) {
        self.world.remove_item(what).unwrap();
        self.forget_what_is_gone();
    }

    fn forget_what_is_gone(&mut self) {
        self.items
            .retain(|_, item| self.world.item(*item).is_some());
    }

    /// All there is, but for what the places have nothing to do with: armor and hitroll are 0.
    pub fn seen(&self) -> Seen {
        let world = &self.world;
        assert_eq!(world.check(), Vec::<String>::new());
        let people = self.characters.iter().map(|(name, id)| (*id, *name));
        let people: BTreeMap<_, _> = people.collect();
        let things: BTreeMap<_, _> = self.items.iter().map(|(name, id)| (*id, *name)).collect();
        let room = |id| self.rooms.iter().position(|(room, _)| *room == id).unwrap();
        let who = |id: CharacterId| people[&id];
        let what = |id: ItemId| things[&id];
        let items = |place| world.items_in(place).map(what).collect();
        let rooms = self.rooms.iter().map(|&(id, night)| {
            let light = world.light(id, night);
            RoomSeen {
                people: world.people(id).map(who).collect(),
                items: items(live::Place::Room(id)),
                dark: !light.shows_people(),
                bright: light.shows_items(),
                empty: world
                    .players_in(world.room(id).unwrap().zone)
                    .next()
                    .is_none(),
            }
        });
        let characters = self.characters.iter().map(|(&name, &id)| {
            let worn = Slot::ALL
                .into_iter()
                .filter_map(|slot| Some((slot.number(), what(world.worn(id, slot)?))));
            let flags = world.flags_of(id).unwrap().affected;
            let position = world.character(id).unwrap().life().position();
            let seen = CharacterSeen {
                room: world.room_of(id).map(room),
                carried: items(live::Place::Carried(id)),
                worn: worn.collect(),
                weight: world.carried_weight(id).into(),
                count: world.carried_count(id) as i64,
                leader: world.leader(id).map(who),
                followers: world.followers(id).map(who).collect(),
                mount: world.mount(id).map(who),
                rider: world.rider(id).map(who),
                flags: flags.0.cast_signed(),
                position: position.number().into(),
                in_hand: world.gold_in(Purse::Hand(id)).unwrap(),
                in_bank: world.gold_in(Purse::Bank(id)).unwrap(),
                ..CharacterSeen::default()
            };
            (name, seen)
        });
        let things = self.items.iter().map(|(&name, &id)| {
            let place = match world.place(id).expect("an item is somewhere") {
                live::Place::Room(at) => Place::Room(room(at)),
                live::Place::Carried(by) => Place::Carried(who(by)),
                live::Place::Worn(by, slot) => Place::Worn(who(by), slot.number()),
                live::Place::Inside(item) => Place::Inside(what(item)),
                live::Place::Lot(_) => unreachable!("nobody sells anything"),
            };
            let seen = ItemSeen {
                place,
                around: world.room_around(id).map(room),
                items: items(live::Place::Inside(id)),
                own_weight: world.item(id).unwrap().weight().into(),
                weight: world.weight(id).into(),
                effects: effects_of(&world.item(id).unwrap().effects),
                coins: world.gold_in(Purse::Pile(id)),
            };
            (name, seen)
        });
        Seen {
            rooms: rooms.collect(),
            characters: characters.collect(),
            items: things.collect(),
        }
    }
}
