//! A thief looks for traps and secret passages. The same room can be searched again.

use super::Skill;
use super::feats::{BY_THE_STEPS, cost};
use super::user::Played;
use super::using::{Able, Drawn, Mana, Scene, Trial};
use crate::commands::whole;
use crate::find::{Things, Wanted, is_named, item};
use crate::random::Random;
use crate::sight::can_see_item;
use crate::spells::working::is_god;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{DoorFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, Place, RoomId};
use crate::world::number::Direction;
use crate::world::template::Room;

/// The third column of dex_app_skill in constants.c.
const TRAPS: [i32; 26] = [
    -25, -25, -20, -20, -15, -15, -10, -10, -5, -5, 0, 0, 0, 0, 0, 0, 0, 0, 5, 5, 10, 10, 15, 15,
    20, 20,
];

const TRIAL: Trial = Trial {
    well: cost(Mana::All, 1),
    ..BY_THE_STEPS
};

/// `do_search`. Even a name that means nothing costs the full mana and a round.
pub(super) fn search(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let name = whole(able.argument());
    let chance = if is_god(stage, me) {
        200
    } else {
        let world = stage.world();
        let (Some(one), Some(quick)) = (world.character(me), world.abilities_of(me)) else {
            return;
        };
        let learned = i32::from(stage.known(Skill::Search).0);
        let level = i32::from(one.life().level());
        (50 + level) * learned / 100 + TRAPS[usize::from(quick.dexterity())]
    };
    let _ = able.draw_first(stage, &TRIAL, |stage| {
        find(stage, me, name, chance);
        Some(Drawn::Well)
    });
}

fn find(stage: &mut impl Played, me: CharacterId, name: &[u8], chance: i32) {
    let way = Direction::typed(name);
    if !name.is_empty() && way.is_none() {
        let Some(thing) = item(stage, me, Wanted::read(name), Things::Anywhere) else {
            return stage.tell(me, "You can't find it!\n\r");
        };
        if !trapped(stage, me, thing, chance) {
            stage.tell(me, "It appears to be safe!\n\r");
        }
        return;
    }
    let Some(here) = stage.world().room_of(me) else {
        return stage.tell(me, "Where are you anyway?\n\r");
    };
    if let Some(way) = way {
        if !exit(stage, me, here, way, chance) {
            stage.tell(me, "You find nothing.\n\r");
        }
        return;
    }
    // A warning about this room uses the full chance. It does not count as finding
    // something at a door or on the floor.
    if stage.world().room(here).is_some_and(teleports) && stage.random().number(1, 100) < chance {
        stage.tell(me, "This is a teleport room!  Better move quick.\n\r");
    }
    let mut found = false;
    for way in Direction::ALL {
        found |= exit(stage, me, here, way, chance / 2);
    }
    let floor: Vec<_> = stage.world().items_in(Place::Room(here)).collect();
    for thing in floor {
        found |= trapped(stage, me, thing, chance / 2);
    }
    if !found {
        stage.tell(me, "You find nothing!\n\r");
    }
}

fn teleports(room: &Room) -> bool {
    room.teleport
        .is_some_and(|teleport| teleport.time > 0 && teleport.to.0 > 0)
}

/// Even a trap that has no charge left is found here.
fn trapped(stage: &mut impl Played, me: CharacterId, thing: ItemId, chance: i32) -> bool {
    let kind = stage
        .world()
        .item(thing)
        .and_then(|thing| thing.kind.known());
    if kind != Some(ItemKind::Trap)
        || !can_see_item(stage, me, thing)
        || stage.random().number(1, 100) >= chance
    {
        return false;
    }
    stage.act(
        &Act::new("$p is trapped!", me).with(thing).hidden(),
        To::Actor,
    );
    true
}

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Beyond {
    Closed,
    Void,
    Room { fatal: bool, teleport: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Warning {
    None,
    Void,
    Fatal,
    Teleport,
}

/// A closed or undiscovered way gives nothing away about its destination. On an open
/// one they may still find the teleport if they overlooked the danger.
fn through(secret: bool, beyond: Beyond, mut finds: impl FnMut() -> bool) -> (bool, Warning) {
    if secret && !finds() {
        return (false, Warning::None);
    }
    let told = match beyond {
        Beyond::Closed => Warning::None,
        Beyond::Void => Warning::Void,
        Beyond::Room { fatal: true, .. } if finds() => Warning::Fatal,
        Beyond::Room { teleport: true, .. } if finds() => Warning::Teleport,
        Beyond::Room { .. } => Warning::None,
    };
    (secret, told)
}

fn exit(
    stage: &mut impl Played,
    me: CharacterId,
    here: RoomId,
    way: Direction,
    chance: i32,
) -> bool {
    let world = stage.world();
    let Some(door) = world.room(here).and_then(|room| room.exits[way].as_ref()) else {
        return false;
    };
    let secret = door.flags.has(DoorFlags::SECRET) || is_named(b"secret", door.keyword.as_bytes());
    let beyond = if door.flags.has(DoorFlags::CLOSED) {
        Beyond::Closed
    } else if let Some(room) = world.find_room(door.to).and_then(|to| world.room(to)) {
        Beyond::Room {
            fatal: room.flags.has(RoomFlags::DEATH),
            teleport: teleports(room),
        }
    } else {
        Beyond::Void
    };
    let (found, warning) = through(secret, beyond, || stage.random().number(1, 100) < chance);
    let line = |what| format!("You find a {what} to the {}.\n\r", way.name());
    if found {
        stage.tell(me, &line("secret exit"));
    }
    match warning {
        Warning::None => (),
        Warning::Void => stage.tell(me, "It leads to the void!\n\r"),
        Warning::Fatal => stage.tell(me, &line("fatal trap")),
        Warning::Teleport => stage.tell(me, &line("teleporter")),
    }
    found || matches!(warning, Warning::Fatal | Warning::Teleport)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No rolls for a danger behind a closed or undiscovered door. At most one warning
    /// about the other side, with the fatal trap first.
    #[kani::proof]
    fn only_a_way_in_sight_shows_what_lies_beyond() {
        let secret: bool = kani::any();
        let beyond: Beyond = kani::any();
        let rolls: [bool; 3] = kani::any();
        let mut count = 0;
        let (found, warning) = through(secret, beyond, || {
            count += 1;
            rolls[count - 1]
        });
        let visible = !secret || rolls[0];
        let first = usize::from(secret);
        let fatal = visible && matches!(beyond, Beyond::Room { fatal: true, .. });
        let warned = fatal && rolls[first];
        let teleport = visible && !warned && matches!(beyond, Beyond::Room { teleport: true, .. });
        let discovered = teleport && rolls[first + usize::from(fatal)];
        let void = visible && matches!(beyond, Beyond::Void);
        kani::cover!(
            secret && !visible && matches!(beyond, Beyond::Room { fatal: true, .. }),
            "a hidden way"
        );
        kani::cover!(
            secret && discovered && fatal,
            "they miss the greater danger"
        );
        kani::cover!(
            warned && matches!(beyond, Beyond::Room { teleport: true, .. }),
            "the greater danger is enough"
        );
        kani::cover!(found && matches!(beyond, Beyond::Closed), "only the door");
        assert!(found == (secret && visible));
        assert!(count == first + usize::from(fatal) + usize::from(teleport));
        assert!((warning == Warning::Fatal) == warned);
        assert!((warning == Warning::Void) == void);
        assert!((warning == Warning::Teleport) == discovered);
    }
}
