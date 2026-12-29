//! Doors and whatever else opens and closes: the commands `open`, `close`, `lock` and `unlock` of
//! `act.move.c`.
//!
//! A door is an exit in each of two rooms. [`work`] is the one function that opens, closes, locks or
//! unlocks one for somebody in the game, and it does it to both sides, so that nobody stands before a
//! closed door through which others walk. Who may do it, and what is read of it, whoever calls
//! it has to know: the commands here, somebody who picks a lock, or one who breaks a door down.
//!
//! A command of a zone changes one side only, and the files have another command for the other one:
//! see [`crate::zones`].

use crate::channels::log::all_gods_read;
use crate::commands::first_that_counts;
use crate::find::{Among, Found, Things, first_letters, is_named, person_or_item};
use crate::slot::Slot;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{ContainerFlags, DoorFlags};
use crate::world::live::{CharacterId, ItemId, Place, RoomId, World};
use crate::world::number::{Direction, ItemNumber};
use crate::world::template::Exit;

/// What is done to a door or a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Open,
    Close,
    Lock,
    Unlock,
}

impl Work {
    pub const ALL: [Work; 4] = [Work::Open, Work::Close, Work::Lock, Work::Unlock];

    /// `open what?`
    fn asks(self) -> &'static str {
        match self {
            Work::Open => "Open what?\n\r",
            Work::Close => "Close what?\n\r",
            Work::Lock => "Lock what?\n\r",
            Work::Unlock => "Unlock what?\n\r",
        }
    }

    fn on_door(self, door: DoorFlags) -> DoorFlags {
        match self {
            Work::Open => door.without(DoorFlags::CLOSED),
            Work::Close => door.with(DoorFlags::CLOSED),
            Work::Lock => door.with(DoorFlags::LOCKED),
            Work::Unlock => door.without(DoorFlags::LOCKED),
        }
    }

    fn on_container(self, container: ContainerFlags) -> ContainerFlags {
        match self {
            Work::Open => container.without(ContainerFlags::CLOSED),
            Work::Close => container.with(ContainerFlags::CLOSED),
            Work::Lock => container.with(ContainerFlags::LOCKED),
            Work::Unlock => container.without(ContainerFlags::LOCKED),
        }
    }
}

/// Opens, closes, locks or unlocks the door on this way out of a room, and its other side, if the
/// way back leads here. Nothing is asked before, and nobody reads of it.
///
/// Says which room has the other side: those who are there may see it move.
pub fn work(world: &mut World, room: RoomId, way: Direction, work: Work) -> Option<RoomId> {
    let here = world.room(room)?.number();
    let front = world.room_mut(room)?.exits[way].as_mut()?;
    front.flags = work.on_door(front.flags);
    let to = front.to;
    let behind = world.find_room(to)?;
    let back = world.room_mut(behind)?.exits[way.opposite()].as_mut()?;
    if back.to != here {
        return None;
    }
    back.flags = work.on_door(back.flags);
    Some(behind)
}

/// What somebody who wants to work it finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lid {
    /// It is a door, or a container that can be closed.
    opens: bool,
    closed: bool,
    locked: bool,
    key: Key,
}

/// Whether somebody could turn the key of a lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    /// There is no keyhole.
    None,
    Missing,
    AtHand,
}

/// Why somebody cannot do this to a door.
fn door_refuses(lid: Lid, work: Work) -> Option<&'static str> {
    let reasons: &[(bool, &'static str)] = match work {
        Work::Open => &[
            (!lid.opens, "That's impossible, I'm afraid.\n\r"),
            (!lid.closed, "It's already open!\n\r"),
            (lid.locked, "It seems to be locked.\n\r"),
        ],
        Work::Close => &[
            (!lid.opens, "That's absurd.\n\r"),
            (lid.closed, "It's already closed!\n\r"),
        ],
        Work::Lock => &[
            (!lid.opens, "That's absurd.\n\r"),
            (!lid.closed, "You have to close it first, I'm afraid.\n\r"),
            (
                lid.key == Key::None,
                "There does not seem to be any keyholes.\n\r",
            ),
            (
                lid.key == Key::Missing,
                "You don't have the proper key.\n\r",
            ),
            (lid.locked, "It's already locked!\n\r"),
        ],
        Work::Unlock => &[
            (!lid.opens, "That's absurd.\n\r"),
            (!lid.closed, "Heck.. it ain't even closed!\n\r"),
            (
                lid.key == Key::None,
                "You can't seem to spot any keyholes.\n\r",
            ),
            (
                lid.key == Key::Missing,
                "You do not have the proper key for that.\n\r",
            ),
            (!lid.locked, "It's already unlocked, it seems.\n\r"),
        ],
    };
    first_that_holds(reasons)
}

/// Why somebody cannot do this to a container.
fn container_refuses(lid: Lid, work: Work) -> Option<&'static str> {
    let reasons: &[(bool, &'static str)] = match work {
        Work::Open => &[
            (!lid.closed, "But it's already open!\n\r"),
            (!lid.opens, "You can't do that.\n\r"),
            (lid.locked, "It seems to be locked.\n\r"),
        ],
        Work::Close => &[
            (lid.closed, "But it's already closed!\n\r"),
            (!lid.opens, "That's impossible.\n\r"),
        ],
        Work::Lock => &[
            (!lid.closed, "Maybe you should close it first...\n\r"),
            (lid.key == Key::None, "That thing can't be locked.\n\r"),
            (
                lid.key == Key::Missing,
                "You don't seem to have the proper key.\n\r",
            ),
            (lid.locked, "It is locked already.\n\r"),
        ],
        Work::Unlock => &[
            (
                lid.key == Key::None,
                "Odd - you can't seem to find a keyhole.\n\r",
            ),
            (
                lid.key == Key::Missing,
                "You don't seem to have the proper key.\n\r",
            ),
            (!lid.locked, "Oh.. it wasn't locked, after all.\n\r"),
        ],
    };
    first_that_holds(reasons)
}

fn first_that_holds(reasons: &[(bool, &'static str)]) -> Option<&'static str> {
    reasons
        .iter()
        .find(|(holds, _)| *holds)
        .map(|(_, why)| *why)
}

/// Whether somebody carries this key, or holds it in their hand: `has_key`.
fn key(world: &World, who: CharacterId, key: ItemNumber) -> Key {
    if key.0 < 0 {
        return Key::None;
    }
    let held = world.worn(who, Slot::Held);
    let mut at_hand = world.items_in(Place::Carried(who)).chain(held);
    match at_hand.any(|item| world.item(item).is_some_and(|item| item.number() == key)) {
        true => Key::AtHand,
        false => Key::Missing,
    }
}

/// Why there is no door where somebody looks for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDoor {
    NotAWay,
    /// Nothing of that name on this way.
    NotThere,
    /// Nothing of that name on any way.
    NotHere,
}

impl NoDoor {
    /// `what` is the name that somebody has typed.
    pub fn text(self, what: &[u8]) -> Vec<u8> {
        match self {
            NoDoor::NotAWay => b"That's not a direction.\n\r".to_vec(),
            NoDoor::NotThere => [b"I see no ", what, b" there.\n\r"].concat(),
            NoDoor::NotHere => [b"I see no ", what, b" here.\n\r"].concat(),
        }
    }
}

/// The way on which somebody finds the door that they name, with the direction or without:
/// `find_door`. Both are in small letters.
///
/// An exit without a name goes by any, if its direction is given. Nobody finds a door by the word
/// `secret` and a direction.
pub fn find(
    world: &World,
    who: CharacterId,
    what: &[u8],
    direction: &[u8],
) -> Result<Direction, NoDoor> {
    let room = world.room_of(who).and_then(|room| world.room(room));
    let exit = |way: Direction| room?.exits[way].as_ref();
    if direction.is_empty() {
        let named = |way: &Direction| {
            let names = exit(*way).and_then(|exit| exit.keyword.present());
            names.is_some_and(|names| is_named(what, names))
        };
        let way = Direction::ALL.into_iter().find(named);
        return way.ok_or(NoDoor::NotHere);
    }
    let way = Direction::typed(direction).ok_or(NoDoor::NotAWay)?;
    match exit(way).ok_or(NoDoor::NotThere)?.keyword.present() {
        None => Ok(way),
        Some(names) if is_named(what, names) && what != b"secret" => Ok(way),
        _ => Err(NoDoor::NotThere),
    }
}

/// Somebody types `open`, `close`, `lock` or `unlock`, and this behind it. Something at hand
/// comes before a door.
pub fn command(stage: &mut impl Stage, who: CharacterId, argument: &[u8], what_to: Work) {
    let (what, rest) = first_that_counts(argument);
    let (direction, _) = first_that_counts(rest);
    if what.is_empty() {
        return stage.tell(who, what_to.asks());
    }
    named(stage, who, argument, &what, &direction, what_to);
}

/// The mayor tries the gate by name on each attempt. A thing called gate
/// still comes first, and the lock still requires a key.
pub(crate) fn gate(stage: &mut impl Stage, who: CharacterId, work: Work) {
    let gate = b"gate";
    named(stage, who, gate, gate, b"", work);
}

fn named(
    stage: &mut impl Stage,
    who: CharacterId,
    argument: &[u8],
    what: &[u8],
    direction: &[u8],
    what_to: Work,
) {
    match meant(stage, who, argument, what, direction) {
        Ok(Meant::Item(item)) => work_container(stage, who, item, what_to),
        Ok(Meant::Door(way)) => work_door(stage, who, way, what_to),
        Err(why) => stage.tell(who, &why.text(what)),
    }
}

enum Meant {
    Item(ItemId),
    Door(Direction),
}

/// What somebody means who has typed these words.
fn meant(
    stage: &impl Stage,
    who: CharacterId,
    argument: &[u8],
    what: &[u8],
    direction: &[u8],
) -> Result<Meant, NoDoor> {
    let among = Among {
        things: Some(Things::AtHand),
        ..Among::default()
    };
    match person_or_item(stage, who, argument, among) {
        Some(Found::Item(item)) => Ok(Meant::Item(item)),
        _ => find(stage.world(), who, what, direction).map(Meant::Door),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    Magic,
    Pick,
}

pub(crate) const YIELDS: &str = "The lock quickly yields to your skills.\n\r";

/// Magic unlocks something at hand or a door, for which nobody needs a key: `cast_knock` in spells.c.
pub fn knock(stage: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if without_key(stage, who, argument, Method::Magic) {
        stage.tell(who, YIELDS);
    }
}

/// A good roll for `pick`. Only a door that yields costs the thief mana.
#[must_use]
pub(crate) fn picks_a_door(stage: &mut impl Stage, who: CharacterId, argument: &[u8]) -> bool {
    without_key(stage, who, argument, Method::Pick)
}

/// Everything but the price and the final reply for a door that yielded.
fn without_key(stage: &mut impl Stage, who: CharacterId, argument: &[u8], by: Method) -> bool {
    let (what, rest) = first_that_counts(argument);
    let (direction, _) = first_that_counts(rest);
    if by == Method::Pick && what.is_empty() {
        stage.tell(who, "Pick what?\n\r");
        return false;
    }
    match meant(stage, who, argument, &what, &direction) {
        Ok(Meant::Item(item)) => unlock_container(stage, who, item, by),
        Ok(Meant::Door(way)) => return unlock_door(stage, who, way, by),
        Err(why) => stage.tell(who, &why.text(&what)),
    }
    false
}

/// Both methods meet the same obstacles in the same order, for containers and doors alike.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    WrongKind,
    Open,
    NoKeyhole,
    Unlocked,
    Resists,
}

fn obstacle(
    right_kind: bool,
    closed: bool,
    key: i32,
    locked: bool,
    resists: bool,
) -> Option<Obstacle> {
    if !right_kind {
        Some(Obstacle::WrongKind)
    } else if !closed {
        Some(Obstacle::Open)
    } else if key < 0 {
        Some(Obstacle::NoKeyhole)
    } else if !locked {
        Some(Obstacle::Unlocked)
    } else if resists {
        Some(Obstacle::Resists)
    } else {
        None
    }
}

fn unlock_container(stage: &mut impl Stage, who: CharacterId, item: ItemId, by: Method) {
    let Some(is) = stage.world().item(item) else {
        return;
    };
    let flags = ContainerFlags(is.values[1]);
    let refused = obstacle(
        is.kind.known() == Some(ItemKind::Container),
        flags.has(ContainerFlags::CLOSED),
        is.values[2],
        flags.has(ContainerFlags::LOCKED),
        flags.has(ContainerFlags::PICKPROOF),
    );
    if let Some(why) = refused {
        let (before, behind, picked) = match why {
            Obstacle::WrongKind => (
                "",
                " is not a container.\n\r ",
                "That's not a container.\n\r",
            ),
            Obstacle::Open => (
                "Silly! ",
                " isn't even closed!\n\r ",
                "Silly - it ain't even closed!\n\r",
            ),
            Obstacle::NoKeyhole => (
                "",
                " doesn't have a lock...\n\r",
                "Odd - you can't seem to find a keyhole.\n\r",
            ),
            Obstacle::Unlocked => (
                "Hehe.. ",
                " wasn't even locked.\n\r",
                "Oho! This thing is NOT locked!\n\r",
            ),
            Obstacle::Resists => (
                "",
                " resists your magic.\n\r",
                "It resists your attempts at picking it.\n\r",
            ),
        };
        if by == Method::Pick {
            return stage.tell(who, picked);
        }
        let text = [before.as_bytes(), is.name.as_bytes(), behind.as_bytes()].concat();
        return stage.tell(who, &text);
    }
    if let Some(is) = stage.world_mut().item_mut(item) {
        is.values[1] = Work::Unlock.on_container(flags).0;
    }
    match by {
        Method::Magic => {
            stage.act(&Act::new("$n magically opens $p", who).with(item), To::Room);
            stage.tell(who, "<Click>\n\r");
        }
        Method::Pick => {
            stage.tell(who, "*Click*\n\r");
            stage.act(&Act::new("$n fiddles with $p.", who).with(item), To::Room);
        }
    }
}

fn unlock_door(stage: &mut impl Stage, who: CharacterId, way: Direction, by: Method) -> bool {
    let Some((room, exit)) = before(stage.world(), who, way) else {
        return false;
    };
    let refused = obstacle(
        exit.flags.has(DoorFlags::ISDOOR),
        exit.flags.has(DoorFlags::CLOSED),
        exit.key.0,
        exit.flags.has(DoorFlags::LOCKED),
        exit.flags.has(DoorFlags::PICKPROOF),
    );
    if let Some(why) = refused {
        let text = match why {
            Obstacle::WrongKind => "That's absurd.\n\r",
            Obstacle::Open => "You realize that the door is already open.\n\r",
            Obstacle::NoKeyhole => "You can't seem to spot any lock to pick.\n\r",
            Obstacle::Unlocked => "Oh.. it wasn't locked at all.\n\r",
            Obstacle::Resists if by == Method::Pick => {
                "You seem to be unable to pick this lock.\n\r"
            }
            Obstacle::Resists => "You seem to be unable to knock this...\n\r",
        };
        stage.tell(who, text);
        return false;
    }
    let (plain, named) = match by {
        Method::Magic => (
            "$n magically opens the lock.",
            "$n magically opens the lock of the ",
        ),
        Method::Pick => ("$n picks the lock.", "$n skillfully picks the lock of the "),
    };
    let act = if exit.keyword.present().is_none() {
        Act::new(plain, who).hidden()
    } else {
        Act::new(Phrase::from(named).words(name(exit)).then("."), who)
    };
    work(stage.world_mut(), room, way, Work::Unlock);
    stage.act(&act, To::Room);
    true
}

fn work_container(stage: &mut impl Stage, who: CharacterId, item: ItemId, what_to: Work) {
    let Some(is) = stage.world().item(item) else {
        return;
    };
    if is.kind.known() != Some(ItemKind::Container) {
        return stage.tell(who, "That's not a container.\n\r");
    }
    let flags = ContainerFlags(is.values[1]);
    let lid = Lid {
        opens: flags.has(ContainerFlags::CLOSEABLE),
        closed: flags.has(ContainerFlags::CLOSED),
        locked: flags.has(ContainerFlags::LOCKED),
        key: key(stage.world(), who, ItemNumber(is.values[2])),
    };
    if let Some(why) = container_refuses(lid, what_to) {
        return stage.tell(who, why);
    }
    if let Some(is) = stage.world_mut().item_mut(item) {
        is.values[1] = what_to.on_container(flags).0;
    }
    let (told, shown) = match what_to {
        Work::Open => ("Ok.\n\r", "$n opens $p."),
        Work::Close => ("Ok.\n\r", "$n closes $p."),
        Work::Lock => ("*Cluck*\n\r", "$n locks $p - 'cluck', it says."),
        Work::Unlock => ("*Click*\n\r", "$n unlocks $p."),
    };
    stage.tell(who, told);
    stage.act(&Act::new(shown, who).with(item), To::Room);
}

fn work_door(stage: &mut impl Stage, who: CharacterId, way: Direction, what_to: Work) {
    let world = stage.world();
    let Some((_, exit)) = before(world, who, way) else {
        return;
    };
    let lid = Lid {
        opens: exit.flags.has(DoorFlags::ISDOOR),
        closed: exit.flags.has(DoorFlags::CLOSED),
        locked: exit.flags.has(DoorFlags::LOCKED),
        key: key(world, who, exit.key),
    };
    if let Some(why) = door_refuses(lid, what_to) {
        return stage.tell(who, why);
    }
    match what_to {
        Work::Open => {
            open(stage, who, way);
            stage.tell(who, "Ok.\n\r");
        }
        Work::Close => close(stage, who, way),
        Work::Lock | Work::Unlock => turn_the_key(stage, who, way, what_to),
    }
}

/// Somebody opens a door, and those on both sides read of it: `open_door`. Nothing is asked
/// before.
pub fn open(stage: &mut impl Stage, who: CharacterId, way: Direction) {
    let Some((room, exit)) = before(stage.world(), who, way) else {
        return;
    };
    let names = exit.keyword.as_bytes();
    let hidden = names == b"secret" || exit.flags.has(DoorFlags::SECRET);
    let text = match hidden && exit.keyword.present().is_some() {
        true => Phrase::from("$n reveals a hidden passage!"),
        false => Phrase::from("$n opens the ").words(name(exit)).then("."),
    };
    let behind = work(stage.world_mut(), room, way, Work::Open);
    stage.act(&Act::new(text, who), To::Room);
    if let Some(behind) = behind {
        read_behind(stage, behind, way, " is opened from the other side.\n\r");
    }
}

/// Somebody breaks a door open, whether it is locked or not, and those behind it read of it. What
/// those before it read, whoever calls this tells them: `raw_unlock_door` and `raw_open_door`. The gods
/// read in the log of a door that has no other side.
pub fn burst(stage: &mut impl Stage, who: CharacterId, way: Direction) {
    let Some((room, exit)) = before(stage.world(), who, way) else {
        return;
    };
    let to = exit.to.0;
    if work(stage.world_mut(), room, way, Work::Unlock).is_none() {
        let from = stage.world().room(room).map_or(0, |room| room.number().0);
        all_gods_read(
            stage,
            &format!("Inconsistent door locks in rooms {from}->{to}"),
        );
    }
    if let Some(behind) = work(stage.world_mut(), room, way, Work::Open) {
        read_behind(stage, behind, way, " is opened from the other side.\n\r");
    }
}

fn close(stage: &mut impl Stage, who: CharacterId, way: Direction) {
    let Some((room, exit)) = before(stage.world(), who, way) else {
        return;
    };
    let text = Phrase::from("$n closes the ").words(name(exit)).then(".");
    let behind = work(stage.world_mut(), room, way, Work::Close);
    stage.act(&Act::new(text, who), To::Room);
    stage.tell(who, "Ok.\n\r");
    if let Some(behind) = behind {
        read_behind(stage, behind, way, " closes quietly.\n\r");
    }
}

/// Nobody behind the door reads that somebody turns the key.
fn turn_the_key(stage: &mut impl Stage, who: CharacterId, way: Direction, what_to: Work) {
    let Some((room, exit)) = before(stage.world(), who, way) else {
        return;
    };
    let (shown, told) = match what_to {
        Work::Lock => ("$n locks the ", "*Click*\n\r"),
        _ => ("$n unlocks the ", "*click*\n\r"),
    };
    let text = Phrase::from(shown).words(name(exit)).then(".");
    work(stage.world_mut(), room, way, what_to);
    stage.act(&Act::new(text, who), To::Room);
    stage.tell(who, told);
}

/// What a door is called in what is read of it: `name_of_door`.
pub fn name(exit: &Exit) -> &[u8] {
    match first_letters(exit.keyword.as_bytes()) {
        b"" | b"secret" => b"door",
        name => name,
    }
}

/// The room that somebody is in, and its exit on this way.
fn before(world: &World, who: CharacterId, way: Direction) -> Option<(RoomId, &Exit)> {
    let room = world.room_of(who)?;
    Some((room, world.room(room)?.exits[way].as_ref()?))
}

/// Everybody in the room behind a door reads what becomes of it. It is `way` for whoever does it.
fn read_behind(stage: &mut impl Stage, behind: RoomId, way: Direction, happens: &str) {
    let room = stage.world().room(behind);
    let Some(back) = room.and_then(|room| room.exits[way.opposite()].as_ref()) else {
        return;
    };
    let text = [b"The ", name(back), happens.as_bytes()].concat();
    stage.tell_room(behind, &text, &[]);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// These are the bits used in act.move.c. A box can be unlocked while open.
    fn doors_and_boxes(accepts: impl FnOnce(Lid, Work) -> bool) {
        let work = match kani::any::<u8>() {
            0 => Work::Open,
            1 => Work::Close,
            2 => Work::Lock,
            _ => Work::Unlock,
        };
        let key = match kani::any::<u8>() {
            0 => Key::None,
            1 => Key::Missing,
            _ => Key::AtHand,
        };
        let has_key = key == Key::AtHand;
        let door = DoorFlags(kani::any());
        let chest = ContainerFlags(kani::any());
        let front = Lid {
            opens: door.has(DoorFlags::ISDOOR),
            closed: door.has(DoorFlags::CLOSED),
            locked: door.has(DoorFlags::LOCKED),
            key,
        };
        let lid = Lid {
            opens: chest.has(ContainerFlags::CLOSEABLE),
            closed: chest.has(ContainerFlags::CLOSED),
            locked: chest.has(ContainerFlags::LOCKED),
            key,
        };
        // A door carries closed and locked in bits 2 and 4, a chest in bits 4 and 8.
        let (d, c) = (door.0, chest.0);
        let (door_ok, chest_ok, next_door, next_chest) = match work {
            Work::Open => (d & 7 == 3, c & 13 == 5, d & !2, c & !4),
            Work::Close => (d & 3 == 1, c & 5 == 1, d | 2, c | 4),
            Work::Lock => (d & 7 == 3 && has_key, c & 12 == 4 && has_key, d | 4, c | 8),
            Work::Unlock => (d & 7 == 7 && has_key, c & 8 == 8 && has_key, d & !4, c & !8),
        };
        kani::cover!(work == Work::Open && door_ok && chest_ok, "open both");
        kani::cover!(work == Work::Close && door_ok && chest_ok, "close both");
        kani::cover!(work == Work::Lock && door_ok && chest_ok, "lock both");
        kani::cover!(work == Work::Unlock && door_ok && chest_ok, "unlock both");
        kani::cover!(work == Work::Unlock && c == 8 && chest_ok, "an open chest");
        kani::cover!(work == Work::Lock && key == Key::Missing, "a missing key");
        assert!(door_refuses(front, work).is_none() == door_ok);
        assert!(accepts(lid, work) == chest_ok);
        assert!(work.on_door(door).0 == next_door);
        assert!(work.on_container(chest).0 == next_chest);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn what_can_be_opened_and_which_bits_change() {
        doors_and_boxes(|lid, work| container_refuses(lid, work).is_none());
    }

    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::should_panic]
    fn refusing_to_unlock_an_open_chest_is_noticed() {
        doors_and_boxes(|lid, work| {
            (work != Work::Unlock || lid.closed) && container_refuses(lid, work).is_none()
        });
    }

    /// No later obstacle is reported in place of the first one.
    #[kani::proof]
    fn only_a_closed_lock_with_a_keyhole_can_yield() {
        let kind: bool = kani::any();
        let closed: bool = kani::any();
        let key: i32 = kani::any();
        let locked: bool = kani::any();
        let proof: bool = kani::any();
        let why = obstacle(kind, closed, key, locked, proof);
        kani::cover!(why == Some(Obstacle::WrongKind), "another kind");
        kani::cover!(why == Some(Obstacle::Open), "already open");
        kani::cover!(why == Some(Obstacle::NoKeyhole), "no keyhole");
        kani::cover!(why == Some(Obstacle::Unlocked), "no need");
        kani::cover!(why == Some(Obstacle::Resists), "resists");
        kani::cover!(why.is_none() && key == 0, "a lock with key zero");
        assert!(match why {
            Some(Obstacle::WrongKind) => !kind,
            Some(Obstacle::Open) => kind && !closed,
            Some(Obstacle::NoKeyhole) => kind && closed && key < 0,
            Some(Obstacle::Unlocked) => kind && closed && key >= 0 && !locked,
            Some(Obstacle::Resists) => kind && closed && key >= 0 && locked && proof,
            None => kind && closed && key >= 0 && locked && !proof,
        });
    }
}
