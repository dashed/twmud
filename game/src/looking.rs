//! What people see when they look around, at somebody, at something or into it, and what they have:
//! `do_look`, `do_examine`, `do_exits`, `do_inventory` and `do_equipment` in `act.info.c`.
//!
//! Whom and what they see at all is [`crate::sight`]'s to say, and whom and what they mean by a
//! name is [`crate::find`]'s. Here is what they read of it.

use crate::calendar::Clock;
use crate::channels::log::the_file_has;
use crate::class::Class;
use crate::commands::{first_that_counts, halves, whole};
use crate::find::{self, Among, Found, People, Things, Wanted, first_letters, is_named};
use crate::random::Chances;
use crate::sight::{can_see_item, is_immortal};
use crate::slot::Slot;
use crate::telling::{Act, Attention, Line, Pages, Telling, To, reported};
use crate::world::code::{Code, ItemKind};
use crate::world::flags::{AffectFlags, DoorFlags, RoomFlags};
use crate::world::live::{CharacterId, Kind, Place, RoomId, World};
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{Extra, Room};
use crate::world::text::Text;
use crate::world::trust::LORD;
use crate::zones::Sweeps;
use rules::position::Position;

mod afar;
mod far;
mod items;
mod people;
mod player;
mod rooms;
mod whereabouts;

pub use afar::{act_from_afar, look_from_afar};
pub use far::{far_look, scan};
pub(crate) use people::{list as list_people, outfit};
pub use player::player;
pub use rooms::exits;
pub use whereabouts::whereabouts;

/// More kinds than these are not counted when listing items or people.
const MOST_KINDS: usize = 50;

/// What looking needs to know, besides the world and who is connected.
pub trait Eyes: Pages + Sweeps + Chances + Clock {
    /// Whoever follows a trail reads where it leads from here, or that it ends: `track`.
    fn follow_trail(&mut self, who: CharacterId);
}

/// All that is there, one line for each kind, and nothing if there is nothing: `list_obj_in_heap`.
pub(crate) fn list(game: &mut impl Pages, who: CharacterId, place: Place) {
    items::list(game, who, place, items::Detail::Plain);
}

/// Somebody types `look` and this behind it: `do_look`.
pub fn look(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) {
    if game.attention(who) == Attention::Away {
        return;
    }
    let Some(room) = game.world().room_of(who) else {
        return;
    };
    if !sees_a_room(game, who, room) {
        return;
    }
    match What::read(argument) {
        What::Around => rooms::show(game, who, room, false),
        What::Room => rooms::show(game, who, room, true),
        What::Way(direction) => look_ahead(game, who, direction),
        What::Inside(name) => look_inside(game, who, name),
        What::At(name) => look_at(game, who, name),
    }
}

/// Whether somebody sees a room in which they stand. If not, they read why, and whose warmth they see
/// in the dark.
fn sees_a_room(game: &mut impl Eyes, who: CharacterId, room: RoomId) -> bool {
    let world = game.world();
    let (Some(is), Some(flags)) = (world.character(who), world.flags_of(who)) else {
        return false;
    };
    let has = |flag| flags.affected.has(flag);
    let Some(shown) = reported(game, who) else {
        return false;
    };
    let position = shown.position.number();
    let asleep = Position::Sleeping.number();
    if position <= asleep || has(AffectFlags::BLIND) {
        game.tell(
            who,
            match position {
                _ if position < asleep => "You can't see anything but stars!\n\r",
                _ if position == asleep => "You can't see anything, you're sleeping!\n\r",
                _ => "You can't see a damn thing, you're blinded!\n\r",
            },
        );
        return false;
    }
    let sees_in_the_dark = is_immortal(is, &game.world().rank(who))
        || has(AffectFlags::GREAT_SIGHT)
        || has(AffectFlags::TRUE_SIGHT);
    if !sees_in_the_dark && !game.light(room).shows_people() {
        let sees_warmth = has(AffectFlags::INFRAVISION);
        game.tell(who, "It is very dark in here...\n\r");
        if sees_warmth {
            people::list(game, who, room);
        }
        return false;
    }
    true
}

/// Whether somebody sees if others are good or evil, and what is on a thing. A paladin needs no spell
/// for it.
fn sees_auras(world: &World, who: CharacterId) -> bool {
    let flags = world.flags_of(who);
    let spell = flags.is_some_and(|flags| flags.affected.has(AffectFlags::SENSE_AURA));
    spell || world.has_class(who, Class::Paladin)
}

/// What somebody wants to see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What<'a> {
    /// They say nothing.
    Around,
    /// The word `room`. That also gives the description to whoever does not want it otherwise.
    Room,
    Way(Direction),
    Inside(&'a [u8]),
    At(&'a [u8]),
}

impl What<'_> {
    fn read(argument: &[u8]) -> What<'_> {
        let words = whole(argument);
        let begins = |with: &[u8]| {
            let start = words.get(..with.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(with))
        };
        let behind = || whole(words.get(3..).unwrap_or_default());
        if begins(b"at ") {
            return What::At(behind());
        }
        if begins(b"in ") {
            return What::Inside(behind());
        }
        if words.eq_ignore_ascii_case(b"room") {
            return What::Room;
        }
        if words.is_empty() {
            return What::Around;
        }
        Direction::typed(words).map_or(What::At(words), What::Way)
    }
}

// ---- To one side ---------------------------------------------------------------------------

fn look_ahead(game: &mut impl Eyes, who: CharacterId, direction: Direction) {
    let world = game.world();
    let (Some(is), Some(flags)) = (world.character(who), world.flags_of(who)) else {
        return;
    };
    let goes_on =
        is_immortal(is, &game.world().rank(who)) || flags.affected.has(AffectFlags::SCRYING);
    let room = world.room_of(who).and_then(|room| world.room(room));
    let exit = room.and_then(|room| room.exits[direction].clone());
    match exit.as_ref().and_then(|exit| exit.description.present()) {
        None => game.tell(who, "You see nothing special.\n\r"),
        Some(text) => game.tell(who, text),
    }
    if let Some(exit) = &exit {
        let door = first_letters(exit.keyword.as_bytes());
        let has = |flag| exit.flags.has(flag);
        let state: &[u8] = if exit.keyword.present().is_none() {
            b""
        } else if has(DoorFlags::CLOSED) {
            match door == b"secret" || has(DoorFlags::SECRET) {
                true => b"",
                false => b"closed",
            }
        } else if has(DoorFlags::ISDOOR) {
            b"open"
        } else {
            b""
        };
        if !state.is_empty() {
            game.tell(who, &[b"The ", door, b" is ", state, b".\n\r"].concat());
        }
    }
    if goes_on {
        let text = format!("You look {}wards.\n\r", direction.name());
        game.tell(who, text.as_bytes());
        // An exit to room 0 leads nowhere.
        if let Some(exit) = exit.filter(|exit| exit.to != RoomNumber(0)) {
            look_behind(game, who, exit.to);
        }
    }
}

/// Whoever looks through a door sees no room that is only for higher gods.
fn look_behind(game: &mut impl Eyes, who: CharacterId, to: RoomNumber) {
    let world = game.world();
    let Some(is) = world.character(who) else {
        return;
    };
    let room = world.find_room(to);
    let Some((there, room)) = room.and_then(|id| Some((id, world.room(id)?))) else {
        let here = world.room_of(who).and_then(|room| world.room(room));
        let here = here.map_or(RoomNumber::NOWHERE, Room::number);
        game.tell(who, "You see swirling chaos.\n\r");
        let text = format!("Character is in room {here} with FAULTY exits!");
        return the_file_has(game, &text);
    };
    if is.kind() != Kind::Player {
        return;
    }
    if room.flags.has(RoomFlags::GOD_RM) && game.world().rank(who).trust < LORD {
        let text =
            b"$CRIf they wanted you nosing around it wouldn't be GOD_ROOM, now would it?\n\r";
        return game.tell(who, Line::Colored(text));
    }
    look_from_afar(game, who, there);
}

// ---- Into something ------------------------------------------------------------------------

/// The second value of a container that is closed: `CONT_CLOSED`.
const CLOSED: i32 = 4;

/// In the chests for gifts everything has its level.
const FOR_GIFTS: [&[u8]; 3] = [
    b"chest donate weapon",
    b"chest donate armor",
    b"chest donate misc",
];

fn look_inside(game: &mut impl Eyes, who: CharacterId, name: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "Look in what?!\n\r");
    }
    let among = Among {
        worn: true,
        things: Some(Things::AtHand),
        ..Among::default()
    };
    let world = game.world();
    let found = match find::person_or_item(game, who, name, among) {
        Some(Found::Item(id)) => world.item(id).map(|item| (id, item)),
        _ => None,
    };
    let Some((id, item)) = found else {
        return game.tell(who, "You do not see that item here.\n\r");
    };
    match item.kind.known() {
        Some(ItemKind::DrinkContainer) => match items::contents(item) {
            None => game.act(&Act::new("It is empty.", who), To::Actor),
            Some(text) => game.tell(who, text.as_bytes()),
        },
        Some(ItemKind::Container) if item.values[1] & CLOSED != 0 => {
            game.tell(who, "It is closed.\n\r");
        }
        Some(ItemKind::Container) => {
            let place = match world.place(id) {
                Some(Place::Carried(_)) => " (carried) : \n\r",
                Some(Place::Worn(..)) => " (used) : \n\r",
                _ => " (here) : \n\r",
            };
            let names = item.name.clone();
            let detail = if FOR_GIFTS.contains(&names.as_bytes()) {
                items::Detail::Levels
            } else {
                items::Detail::Plain
            };
            game.tell(who, first_letters(names.as_bytes()));
            game.tell(who, place);
            items::list(game, who, Place::Inside(id), detail);
        }
        _ => game.tell(who, "That is not a container.\n\r"),
    }
}

// ---- At somebody or something --------------------------------------------------------------

fn look_at(game: &mut impl Eyes, who: CharacterId, name: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "Look at what?\n\r");
    }
    let among = Among {
        people: Some(People::Here),
        worn: true,
        things: Some(Things::AtHand),
    };
    let item = match find::person_or_item(game, who, name, among) {
        Some(Found::Person(other)) => {
            people::closely(game, who, other);
            if other != who {
                let act = Act::new("$n looks at you.", who).towards(other);
                game.act(&act.hidden(), To::Other);
                let act = Act::new("$n looks at $N.", who).towards(other);
                game.act(&act.hidden(), To::Room);
            }
            return;
        }
        Some(Found::Item(item)) => Some(item),
        None => None,
    };
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    if let Some(text) = room.and_then(|room| described(&room.extras, name)) {
        let text = text.clone();
        return game.page(who, text.as_bytes());
    }
    // What the name means among the descriptions can be another item.
    let text = described_on_an_item(game, who, name).cloned();
    if let Some(text) = &text {
        game.page(who, text.as_bytes());
    }
    match (item, text) {
        (Some(item), None) => items::show(game, who, item, items::Words::Closely),
        (Some(item), Some(_)) => items::show(game, who, item, items::Words::None),
        (None, None) => game.tell(who, "You do not see that here.\n\r"),
        (None, Some(_)) => {}
    }
}

/// `find_ex_description`
fn described<'a>(extras: &'a [Extra], name: &[u8]) -> Option<&'a Text> {
    let means = |extra: &&Extra| is_named(name, extra.keywords.as_bytes());
    let text = extras.iter().find(means).map(|extra| &extra.description);
    text.filter(|text| !text.as_bytes().is_empty())
}

/// The first description of that name on what they wear, what they carry and what lies there, of all
/// that they see.
fn described_on_an_item<'a>(
    game: &'a impl Eyes,
    who: CharacterId,
    name: &[u8],
) -> Option<&'a Text> {
    let world = game.world();
    let worn = Slot::ALL.iter().filter_map(|slot| world.worn(who, *slot));
    let carried = world.items_in(Place::Carried(who));
    let floor = world.room_of(who).map(Place::Room);
    let lying = floor.into_iter().flat_map(|floor| world.items_in(floor));
    worn.chain(carried)
        .chain(lying)
        .filter(|item| can_see_item(game, who, *item))
        .find_map(|item| described(&world.item(item)?.extras, name))
}

fn at(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) {
    look(game, who, &[b"at ", argument].concat());
}

/// The first word as typed can name a spell book anywhere. For everything else,
/// they look at what they named, with all the words they typed.
pub fn read(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) {
    let (word, _) = halves(argument);
    let item = find::item(game, who, Wanted::read(word), Things::Anywhere);
    let book = item
        .and_then(|id| game.world().item(id))
        .filter(|it| it.kind == ItemKind::SpellBook.into());
    let Some(book) = book else {
        return at(game, who, argument);
    };
    let text = crate::spells::identify::book_text(book);
    game.tell(who, &text);
}

/// They look at something, and if it can hold something, into it: `do_examine`.
pub fn examine(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) {
    at(game, who, argument);
    let (name, _) = first_that_counts(argument);
    let name = &name[..];
    if name.is_empty() {
        return game.tell(who, "Examine what?\n\r");
    }
    let among = Among {
        worn: true,
        things: Some(Things::AtHand),
        ..Among::default()
    };
    let Some(Found::Item(item)) = find::person_or_item(game, who, name, among) else {
        return;
    };
    let kind = game.world().item(item).and_then(|item| item.kind.known());
    if let Some(ItemKind::DrinkContainer | ItemKind::Container) = kind {
        game.tell(who, "When you look inside, you see:\n\r");
        look(game, who, &[b"in ", argument].concat());
    }
}

// ---- What they have ------------------------------------------------------------------------

/// `do_inventory`
pub fn inventory(game: &mut impl Eyes, who: CharacterId) {
    game.tell(who, "You are carrying:\n\r");
    list(game, who, Place::Carried(who));
}

/// `do_equipment`
pub fn equipment(game: &mut impl Eyes, who: CharacterId) {
    game.tell(who, "You are using:\n\r");
    people::equipment(game, who, who);
}
