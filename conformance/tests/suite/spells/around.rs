//! What a spell does to what is around its caster: it opens a lock, or changes the weather.

use conformance::spells::{Door, Event, Person, Place, Scene, Seen, Thing};
use ephyra::Source;
use game::world::code::ItemKind;
use game::world::flags::{ContainerFlags, DoorFlags};
use game::world::number::{Direction, ItemNumber, RoomNumber};

use super::rarely;

/// Parts of what somebody reads of a lock, each of them once.
pub(super) const OF_LOCKS: [&str; 17] = [
    " is not a container.",
    " isn't even closed!",
    " doesn't have a lock...",
    " wasn't even locked.",
    " resists your magic.",
    "<Click>",
    " magically opens ",
    "That's absurd.",
    "the door is already open.",
    "any lock to pick.",
    "it wasn't locked at all.",
    "unable to knock this...",
    "magically opens the lock of the ",
    "magically opens the lock.",
    "The lock quickly yields to your skills.",
    "That's not a direction.",
    "I see no ",
];

/// The same, of the weather.
pub(super) const OF_THE_SKY: [&str; 13] = [
    "Do you want it to get better or worse?",
    "You need to be outside.",
    "The clouds disappear.",
    "The rain has stopped.",
    "The snow has stopped.",
    "it is still raining.",
    "it is still snowing.",
    "The sky is getting cloudy.",
    "It starts to rain.",
    "It starts to snow.",
    "in lightning storm.",
    "in a blizzard.",
    "The lightning has gone",
];

/// What has been read of all that.
pub(super) fn noted(seen: &Seen) -> Vec<&'static str> {
    let read = |part: &&str| {
        seen.events.iter().any(|event| match event {
            Event::Reads { text, .. } => text.contains(*part),
            _ => false,
        })
    };
    let all = OF_LOCKS.iter().chain(&OF_THE_SKY);
    all.copied().filter(read).collect()
}

/// What somebody types who wants another weather.
pub(super) fn weather(g: &mut Source) -> String {
    let words = [
        (6, "better"),
        (6, "worse"),
        (1, "the BETTER one"),
        (1, "  Worse"),
        (1, ""),
        (1, "bett"),
        (1, "to rain"),
    ];
    g.weighted(&words).to_string()
}

/// There is none with this number.
const NO_ROOM: RoomNumber = RoomNumber(9);

/// What doors are called here. Many have no name, as the lock of these is seldom read of otherwise.
const NAMES: [&str; 7] = ["", "", "", "door", "gate oak", "secret", "hatch secret"];

/// What somebody types who means a door.
pub(crate) fn door(g: &mut Source) -> String {
    let name = *g.pick(&[
        "door", "gate", "oak", "hatch", "Door", "the door", "secret", "x", "",
    ]);
    let way = match rarely(g, 3) {
        true => "",
        false => *g.pick(&[
            "north", "n", "E", "south", "west", "up", "d", "in up", "side", "northe",
        ]),
    };
    format!("{name} {way}")
}

/// Doors on some of the ways, most with a lock, and most of them with another side. And what is in
/// the room can be locked as well.
pub(crate) fn locks(g: &mut Source, scene: &mut Scene) {
    let key = |g: &mut Source| ItemNumber(*g.pick(&[-1, 0, 3022, 3022, 3022]));
    let lid = |g: &mut Source| {
        let mut flags = DoorFlags::default();
        for (flag, not) in [
            (DoorFlags::ISDOOR, 8),
            (DoorFlags::CLOSED, 6),
            (DoorFlags::LOCKED, 5),
        ] {
            if !rarely(g, not) {
                flags = flags.with(flag);
            }
        }
        for flag in [DoorFlags::PICKPROOF, DoorFlags::SECRET] {
            if rarely(g, 5) {
                flags = flags.with(flag);
            }
        }
        flags
    };
    for way in Direction::ALL {
        if rarely(g, 3) {
            continue;
        }
        let to = *g.pick(&[Place::Near, Place::Far, Place::Here]);
        let is_there = !rarely(g, 6);
        scene.doors.push(Door {
            from: Place::Here,
            way,
            to: match is_there {
                true => to.room(),
                false => *g.pick(&[RoomNumber::NOWHERE, NO_ROOM]),
            },
            names: g.pick(&NAMES),
            flags: lid(g),
            key: key(g),
        });
        if is_there && to != Place::Here && !rarely(g, 4) {
            scene.doors.push(Door {
                from: to,
                way: way.opposite(),
                to: g.weighted(&[(4, Place::Here), (1, Place::Near)]).room(),
                names: g.pick(&NAMES),
                flags: lid(g),
                key: key(g),
            });
        }
    }
    for thing in &mut scene.things {
        if is_container(thing) {
            thing.values[1] = [
                (ContainerFlags::CLOSEABLE, 5),
                (ContainerFlags::CLOSED, 6),
                (ContainerFlags::LOCKED, 5),
            ]
            .into_iter()
            .fold(0, |flags, (flag, not)| match rarely(g, not) {
                true => flags,
                false => flags | flag.0,
            });
            if rarely(g, 3) {
                thing.values[1] |= ContainerFlags::PICKPROOF.0;
            }
            thing.values[2] = key(g).0;
        }
    }
}

fn is_container(thing: &Thing) -> bool {
    let kinds = &conformance::spells::Kinds::Some.known().items;
    let kind = kinds.find(thing.number).and_then(|kind| kind.kind.known());
    kind == Some(ItemKind::Container)
}

/// Any weather, doors, and people who are outdoors elsewhere.
pub(super) fn likely(g: &mut Source, scene: &mut Scene) {
    locks(g, scene);
    scene.sky = g.int(0..4);
    for who in 1..scene.people.len() {
        let one = &scene.people[who];
        let is_met = |other: &Person| [other.rides, other.fights].contains(&Some(who));
        let is_bound = one.rides.is_some() || one.fights.is_some();
        if !is_bound && !scene.people.iter().any(is_met) {
            // Some are here most of the time: what is done to a lock is told to others only.
            let places = [(2, Place::Here), (1, Place::Near), (1, Place::Far)];
            scene.people[who].place = *g.weighted(&places);
        }
    }
}
