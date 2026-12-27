//! Who and what somebody means by a name: `find.c` of the C++ server.
//!
//! The word that was typed is read once, into a [`Wanted`]. Which one is `2.sword` depends on the order
//! in which a place is gone through, and on whom and what the finder sees: only those count. Both are
//! decided here and nowhere else. What is found is a handle.
//!
//! Where nobody looks, as in a program or a shop, everybody counts: see [`unseen`].

use crate::sight::{View, can_see, can_see_item};
use crate::slot::Slot;
use crate::world::live::{CharacterId, ItemId, Place};
use crate::world::template::{ItemTemplate, MonsterTemplate, Numbered, Table};

mod each;
pub mod far;
mod name;
#[cfg(kani)]
mod proofs;
pub mod unseen;

pub use each::Each;
pub use name::{Asked, Wanted, best_named, first_letters, is_named};

/// A kind that the server lists by name as well as by number. Its index
/// spelling can differ from the name of the living monster or actual item.
pub trait Indexed: Numbered {
    fn index_name(&self) -> &[u8];
}

impl Indexed for MonsterTemplate {
    fn index_name(&self) -> &[u8] {
        self.index_name.as_bytes()
    }
}

impl Indexed for ItemTemplate {
    fn index_name(&self) -> &[u8] {
        self.index_name.as_bytes()
    }
}

/// The first match in file order, even when two entries have the same number.
pub fn in_index<'a, K: Indexed>(kinds: &'a Table<K>, word: &[u8]) -> Option<(usize, &'a K)> {
    kinds
        .iter()
        .enumerate()
        .find(|(_, kind)| is_named(word, kind.index_name()))
}

/// Among whom somebody is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum People {
    /// In the room of the finder, who also is `me` and `self`. Whoever came last is the first:
    /// `get_char_room_vis`.
    Here,
    /// In all the world, from the newest to the oldest: `get_char_vis_world`.
    World,
    /// Here, and then in all the world, where the count begins anew: `get_char_vis`.
    HereOrInTheWorld,
}

/// Among what something is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Things {
    /// In one place. What came there last is the first: `get_obj_in_list_vis`.
    In(Place),
    /// The same for what the finder carries.
    Carried,
    /// The same for the floor of the room that the finder is in.
    OnTheFloor,
    /// What the finder carries and then what is on the floor, where the count goes on:
    /// `get_obj_vis_accessible`.
    AtHand,
    /// What the finder wears, in the order of the slots. A number is part of the name here, so
    /// `2.ring` finds nothing: `get_obj_in_equip_vis`.
    Worn,
    /// In the same order, on somebody else.
    WornBy(CharacterId),
    /// In all the world, from the newest to the oldest: `get_obj_vis_world`.
    World,
    /// What is carried, then the floor, then all the world, and the count begins anew each time:
    /// `get_obj_vis`.
    Anywhere,
}

/// Somebody whom the finder sees, or the finder.
pub fn person(
    view: &impl View,
    finder: CharacterId,
    wanted: Wanted,
    among: People,
) -> Option<CharacterId> {
    let world = view.world();
    let counts = |who: CharacterId| {
        let name = world.name_of(who);
        name.is_some_and(|name| is_named(wanted.name(), name)) && can_see(view, finder, who)
    };
    match among {
        People::Here if wanted.is_oneself() => world.character(finder).map(|_| finder),
        People::Here => wanted.among(world.people(world.room_of(finder)?), counts),
        People::World => wanted.among(world.characters().map(|(who, _)| who), counts),
        People::HereOrInTheWorld => person(view, finder, wanted, People::Here)
            .or_else(|| person(view, finder, wanted, People::World)),
    }
}

pub(crate) fn means_item(view: &impl View, finder: CharacterId, name: &[u8], item: ItemId) -> bool {
    let names = view.world().item(item).map(|item| item.name.as_bytes());
    names.is_some_and(|names| is_named(name, names)) && can_see_item(view, finder, item)
}

/// Something that the finder sees.
pub fn item(
    view: &impl View,
    finder: CharacterId,
    wanted: Wanted,
    among: Things,
) -> Option<ItemId> {
    let world = view.world();
    let means = |name: &[u8], item| means_item(view, finder, name, item);
    let counts = |item| means(wanted.name(), item);
    let carried = Place::Carried(finder);
    let floor = world.room_of(finder).map(Place::Room);
    let at = |place| world.items_in(place);
    let then = |among| item(view, finder, wanted, among);
    match among {
        Things::In(place) => wanted.among(at(place), counts),
        Things::Carried => wanted.among(at(carried), counts),
        Things::OnTheFloor => wanted.among(at(floor?), counts),
        Things::AtHand => wanted.among(at(carried).chain(floor.into_iter().flat_map(at)), counts),
        Things::Worn => then(Things::WornBy(finder)),
        Things::WornBy(who) => {
            let mut worn = Slot::ALL.iter().filter_map(|slot| world.worn(who, *slot));
            worn.find(|item| means(wanted.typed(), *item))
        }
        Things::World => wanted.among(world.items().map(|(item, _)| item), counts),
        Things::Anywhere => then(Things::Carried)
            .or_else(|| then(Things::OnTheFloor))
            .or_else(|| then(Things::World)),
    }
}

/// Where [`person_or_item`] looks, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Among {
    pub people: Option<People>,
    /// What the finder wears, also what they do not see. Only the whole list of its names means it,
    /// so a `sword long` is not a `sword`.
    pub worn: bool,
    pub things: Option<Things>,
}

/// What [`person_or_item`] has found. Where an item is, the world knows: `World::place`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Person(CharacterId),
    Item(ItemId),
}

/// The three commands that use `generic_find` with only `FIND_CHAR_WORLD`.
/// It tries the room first, including `me` and `self`, before the world.
pub(crate) fn named_person(
    game: &impl View,
    who: CharacterId,
    argument: &[u8],
) -> Option<CharacterId> {
    let among = Among {
        people: Some(People::HereOrInTheWorld),
        ..Among::default()
    };
    match person_or_item(game, who, argument, among)? {
        Found::Person(other) => Some(other),
        Found::Item(_) => None,
    }
}

/// Somebody or something that a text means: `generic_find`.
///
/// Of a text with more than one word only the last counts, but for `the`, `in`, `on` and `at`. So `open
/// gate north` finds nothing here, and the caller looks for a door, also where a gate lies about.
pub fn person_or_item(
    view: &impl View,
    finder: CharacterId,
    text: &[u8],
    among: Among,
) -> Option<Found> {
    let word = name::word_to_find(text);
    if word.is_empty() {
        return None;
    }
    let wanted = Wanted::read(word);
    let people = |people| person(view, finder, wanted, people);
    if let Some(who) = among.people.and_then(people) {
        return Some(Found::Person(who));
    }
    let world = view.world();
    let worn = |slot: &Slot| {
        let item = world.worn(finder, *slot)?;
        let names = world.item(item)?.name.as_bytes();
        names.eq_ignore_ascii_case(word).then_some(item)
    };
    if among.worn
        && let Some(item) = Slot::ALL.iter().find_map(worn)
    {
        return Some(Found::Item(item));
    }
    let things = |things| item(view, finder, wanted, things);
    among.things.and_then(things).map(Found::Item)
}
