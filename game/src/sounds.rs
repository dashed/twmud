//! What monsters and items can be heard doing by themselves: a dog barks, a fountain splashes.
//!
//! Each has a timer all the time, and when it goes off there is a sound one time in six. Whoever
//! makes a monster or an item asks for the first one; [`crate::newcomers`] does so.

use crate::pulse::Heart;
use crate::random::{Chances, Random};
use crate::sight::{View, is_immortal};
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{Character, CharacterId, Item, ItemId, Kind, RoomId, World};
use crate::world::number::Direction;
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
            Source::Item(item) => of_item(world.item(item)?),
        }
    }
}

/// The pulses from one sound of an item to the next, if it makes any.
pub(crate) fn of_item(item: &Item) -> Option<i32> {
    let pulses = item.values[0];
    (item.kind.known() == Some(ItemKind::Audio) && pulses != 0).then_some(pulses)
}

/// The timer of a [`Source`]. There is one for each, and only this module makes them:
///
/// ```compile_fail,E0423
/// use game::{sounds::{Sounding, Source}, world::live::ItemId};
/// fn another(item: ItemId) -> Sounding {
///     Sounding(Source::Item(item))
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Sounding(Source);

impl Sounding {
    pub fn source(&self) -> Source {
        self.0
    }
}

/// After how many pulses something new makes its first sound, if it makes one every so many. In the
/// first pulse of an hour, which is that in which a server starts, not all begin together.
pub(crate) fn first<T>(
    pulses: Option<i32>,
    heart: &Heart<T>,
    random: &mut impl Random,
) -> Option<i32> {
    let pulses = pulses?;
    Some(match heart.tick().of_the_hour().number() {
        0 => random.number(0, pulses),
        _ => pulses,
    })
}

/// Something new makes its [`first`] sound after so many pulses.
pub(crate) fn wait<T: From<Sounding>>(what: Source, first: Option<i32>, heart: &mut Heart<T>) {
    if let Some(first) = first {
        heart.in_pulses(first, Sounding(what).into());
    }
}

/// Somebody hears a sound, and is to read this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub by: CharacterId,
    pub text: Vec<u8>,
}

/// The timer has gone off: `mob_sound_proc` and `obj_sound_timer`. It is asked for again here.
pub fn due<T: From<Sounding>>(
    timer: Sounding,
    world: &World,
    heart: &mut Heart<T>,
    random: &mut impl Random,
) -> Vec<Heard> {
    let Some(pulses) = timer.0.pulses(world) else {
        return Vec::new();
    };
    let heard = match random.number(0, 5) {
        0 => heard(timer.0, world),
        _ => Vec::new(),
    };
    heart.in_pulses(pulses, timer.into());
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
            let text = text.filter(|text| !text.is_empty());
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
    let now = who.life().position().number();
    let usual = who.traits().default_position.number();
    let asleep = Position::Sleeping as i8;
    if usual <= asleep {
        return if now == usual { own() } else { None };
    }
    match now.cmp(&asleep) {
        std::cmp::Ordering::Greater => own(),
        std::cmp::Ordering::Equal => {
            let snores = b" snores loudly.\n\r";
            let near = [who.about().short_description.as_bytes(), snores].concat();
            Some((near, b"You hear a loud snore nearby.\n\r".to_vec()))
        }
        std::cmp::Ordering::Less => None,
    }
}

/// `MakeNoise`: it is heard in the room, and in each room that an exit leads to, once for each of
/// the exits.
fn spread(world: &World, room: RoomId, near: &[u8], far: &[u8]) -> Vec<Heard> {
    let hears = |who: CharacterId| {
        let position = world.character(who).map(|who| who.life().position());
        let flags = world.flags_of(who).unwrap_or_default();
        !flags.affected.has(AffectFlags::SILENCE)
            && position.is_some_and(|now| now.number() > Position::Sleeping as i8)
    };
    let mut all = Vec::new();
    for by in world.people(room) {
        let who = world.character(by);
        if who.is_some_and(|who| who.kind() == Kind::Player) && hears(by) {
            all.push(Heard {
                by,
                text: near.to_vec(),
            });
        }
    }
    let Some(room) = world.room(room) else {
        return all;
    };
    for direction in Direction::ALL {
        let next = room.exits[direction].as_ref();
        let Some(next) = next.and_then(|exit| world.find_room(exit.to)) else {
            continue;
        };
        for by in world.people(next) {
            // Here a player in the shape of a monster hears it, too.
            if world.character(by).is_some_and(Character::is_player) && hears(by) {
                all.push(Heard {
                    by,
                    text: far.to_vec(),
                });
            }
        }
    }
    all
}
