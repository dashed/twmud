//! What monsters and items can be heard doing by themselves: a dog barks, a fountain splashes.
//!
//! Each has a timer all the time, and when it goes off there is a sound one time in six. Whoever
//! makes a monster or an item asks for the first one; [`crate::newcomers`] does so.

use crate::commands::is_space;
use crate::newcomers::Parts;
use crate::random::{Chances, Random};
use crate::sight::{View, is_immortal};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{Character, CharacterId, Item, ItemId, Kind, RoomId, World};
use crate::world::template::{ItemTemplate, Room};
use crate::world::text::Text;
use rules::position::Position;

/// A monster is due every so many pulses: `PULSE_SOUND`.
const MONSTER: i32 = 15;

/// Why somebody cannot make a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// They are under a spell.
    Theirs,
    /// Of the room, for all but gods.
    Around,
}

impl Silence {
    pub fn text(self) -> &'static str {
        match self {
            Silence::Theirs => "You are silenced, you can't make a sound!\n\r",
            Silence::Around => "You are in a silence zone, you can't make a sound!\n\r",
        }
    }
}

/// What keeps somebody from making a sound now, if anything does: `apply_soundproof` in utility.c.
pub fn silence(view: &impl View, who: CharacterId) -> Option<Silence> {
    let world = view.world();
    let is = world.character(who)?;
    if is_silenced(world, who) {
        return Some(Silence::Theirs);
    }
    let heard = is_immortal(is, &view.world().rank(who)) || !is_in_silence(world, who);
    (!heard).then_some(Silence::Around)
}

/// Whether nothing that others say reaches somebody now, gods or not: `check_soundproof`.
pub fn is_deaf(world: &World, who: CharacterId) -> bool {
    is_silenced(world, who) || is_in_silence(world, who)
}

fn is_silenced(world: &World, who: CharacterId) -> bool {
    let flags = world.flags_of(who).unwrap_or_default();
    flags.affected.has(AffectFlags::SILENCE)
}

fn is_in_silence(world: &World, who: CharacterId) -> bool {
    let room = world.room_of(who).and_then(|room| world.room(room));
    room.is_some_and(|room| room.flags.has(RoomFlags::SILENCE))
}

/// What makes a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Monster(CharacterId),
    Item(ItemId),
}

impl Source {
    pub fn is_there(self, world: &World) -> bool {
        match self {
            Source::Monster(who) => world.character(who).is_some(),
            Source::Item(item) => world.item(item).is_some(),
        }
    }

    /// The pulses from one time to the next, if it makes any sound.
    pub(crate) fn pulses(self, world: &World) -> Option<i32> {
        match self {
            Source::Monster(who) => world
                .character(who)?
                .about()
                .sounds
                .as_ref()
                .map(|_| MONSTER),
            // Only a sounding item got a timer. From now on obj_sound_timer takes the
            // interval on the item itself, even if its kind has changed since the save.
            Source::Item(item) => Some(world.item(item)?.values[0]),
        }
    }
}

/// The pulses from one sound of an item to the next, if it makes any.
pub(crate) fn of_item(item: &Item) -> Option<i32> {
    interval(item.kind, item.values[0])
}

/// For the first sound of a saved item that the world still knows.
pub(crate) fn of_kind(kind: &ItemTemplate) -> Option<i32> {
    interval(kind.kind, kind.values[0])
}

fn interval(kind: Coded<ItemKind>, pulses: i32) -> Option<i32> {
    (kind.known() == Some(ItemKind::Audio) && pulses != 0).then_some(pulses)
}

/// The timer of a [`Source`]. There is one for each, and only this module makes them:
///
/// ```compile_fail,E0423
/// use game::{sounds::{Sounding, Source}, world::live::ItemId};
/// fn another(item: ItemId) -> Sounding {
///     Sounding(Source::Item(item), Default::default())
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Sounding(Source, Text);

impl Sounding {
    pub fn source(&self) -> Source {
        self.0
    }

    /// The name it had when it began. The timer keeps this even if the item is renamed.
    pub(crate) fn tag(&self) -> Vec<u8> {
        let start = match self.0 {
            Source::Monster(_) => "sound ",
            Source::Item(_) => "object sound ",
        };
        let name = self.1.as_bytes();
        let name = &name[..name.len().min(255 - start.len())];
        [start.as_bytes(), name].concat()
    }
}

/// After how many pulses something new makes its first sound, if it makes one every so many. As a server
/// starts, and in the first pulse of an hour, not all begin together.
pub(crate) fn first(pulses: Option<i32>, parts: &mut Parts<'_, impl Random>) -> Option<i32> {
    let pulses = pulses?;
    Some(match parts.much_comes() {
        true => parts.random.number(0, pulses),
        false => pulses,
    })
}

/// Something new makes its [`first`] sound after so many pulses.
pub(crate) fn wait(what: Source, first: Option<(i32, Text)>, world: &mut World) {
    if let Some((first, name)) = first {
        world.waits(first, Sounding(what, name));
    }
}

/// Somebody hears a sound, and is to read this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub by: CharacterId,
    pub text: Vec<u8>,
}

/// The timer has gone off: `mob_sound_proc` and `obj_sound_timer`. It waits for the next time here.
pub fn due(timer: Sounding, world: &mut World, random: &mut impl Random) -> Vec<Heard> {
    let Some(pulses) = timer.0.pulses(world) else {
        return Vec::new();
    };
    let heard = match random.number(0, 5) {
        0 => heard(timer.0, world),
        _ => Vec::new(),
    };
    world.waits(pulses, timer);
    heard
}

/// A monster has a turn of its own, in which it may be heard as well: `mobile_sounds`. A player in the
/// shape of one is not.
pub fn by_itself(who: CharacterId, game: &mut (impl View + Chances)) -> Vec<Heard> {
    let is_heard = |who: &Character| who.about().sounds.is_some() && !who.is_player();
    if !game.world().character(who).is_some_and(is_heard) || game.random().number(0, 5) != 0 {
        return Vec::new();
    }
    heard(Source::Monster(who), game.world())
}

/// Who hears it now, and as what.
fn heard(what: Source, world: &World) -> Vec<Heard> {
    let noise = match what {
        Source::Monster(who) => world.room_of(who).zip(noise(who, world)),
        Source::Item(item) => {
            let text = world
                .item(item)
                .map(|item| item.action_description.as_bytes().to_vec());
            world
                .room_around(item)
                .zip(text.map(|text| (text.clone(), text)))
        }
    };
    noise.map_or_else(Vec::new, |(room, (near, far))| {
        spread(world, room, &near, &far)
    })
}

/// What a monster sounds like from near and from the next room. One that usually sleeps makes its
/// sounds asleep, and any other one snores then.
fn noise(who: CharacterId, world: &World) -> Option<(Vec<u8>, Vec<u8>)> {
    let who = world.character(who)?;
    let own = || {
        let sounds = who.about().sounds.as_ref()?;
        Some((
            sounds.in_the_room.as_bytes().to_vec(),
            sounds.next_door.as_bytes().to_vec(),
        ))
    };
    let (now, usual) = (who.life().position(), who.traits().default_position);
    if !usual.is_above(Position::Sleeping) {
        return if now == usual { own() } else { None };
    }
    if now.is_above(Position::Sleeping) {
        return own();
    }
    (now == Position::Sleeping.into()).then(|| {
        let snores = b" snores loudly.\n\r";
        let near = [who.about().short_description.as_bytes(), snores].concat();
        (near, b"You hear a loud snore nearby.\n\r".to_vec())
    })
}

/// MakeNoise and mpsend around both use the listener's silence and position.
/// Paralysis keeps them from noticing a room act, but they still hear this.
fn hears(position: Coded<Position>, affected: AffectFlags) -> bool {
    position.is_above(Position::Sleeping) && !affected.has(AffectFlags::SILENCE)
}

fn listeners(
    world: &World,
    room: RoomId,
    eligible: impl Fn(&Character) -> bool,
) -> impl Iterator<Item = CharacterId> {
    world.people(room).filter(move |&by| {
        let Some(who) = world.character(by) else {
            return false;
        };
        eligible(who)
            && hears(
                who.life().position(),
                world.flags_of(by).unwrap_or_default().affected,
            )
    })
}

/// A player in the shape of a monster hears from next door too, once for each
/// exit in direction order, even if the door is shut.
pub(crate) fn next_door(world: &World, room: &Room) -> impl Iterator<Item = CharacterId> {
    let rooms = room
        .exits
        .iter()
        .filter_map(move |(_, exit)| world.find_room(exit.as_ref()?.to));
    rooms.flat_map(move |next| listeners(world, next, Character::is_player))
}

/// `MakeNoise`: it is heard in the room, and in each room that an exit leads to, once for each of
/// the exits. Nobody hears a text with nothing in it, or only the end of a line (compat/0373).
fn spread(world: &World, room: RoomId, near: &[u8], far: &[u8]) -> Vec<Heard> {
    let is_sound = |text: &[u8]| !text.iter().all(|byte| is_space(*byte));
    let mut all = Vec::new();
    if is_sound(near) {
        for by in listeners(world, room, |who| who.kind() == Kind::Player) {
            all.push(Heard {
                by,
                text: near.to_vec(),
            });
        }
    }
    if let Some(room) = world.room(room).filter(|_| is_sound(far)) {
        for by in next_door(world, room) {
            all.push(Heard {
                by,
                text: far.to_vec(),
            });
        }
    }
    all
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn silence_and_sleep_keep_a_sound_out() {
        let position = Coded::from_number(kani::any());
        let affected = AffectFlags(kani::any());
        let heard = hears(position, affected);
        // POSITION_SLEEPING and AFF_SILENCE in structs.h, for every signed
        // position number and every combination of effects.
        assert_eq!(
            heard,
            position.number() > 4 && affected.0 & 0x0020_0000 == 0
        );
        kani::cover!(heard && affected.0 & 0x4000 != 0, "paralysed and listening");
        kani::cover!(!heard && position.number() == 8, "silenced while standing");
    }
}
