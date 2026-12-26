//! Where a thrown item lands in `do_throw` and `throw_weapon`.

use conformance::spells::{At, Door, Event, Person, Place, Thing};
use game::class::Class;
use game::skills::Skill;
use game::world::flags::DoorFlags;
use game::world::number::{Direction, ItemNumber, RoomNumber};

use crate::spells::{in_a_field, rig, somebody};

const ARROWS: [ItemNumber; 4] = [
    ItemNumber(58),
    ItemNumber(57),
    ItemNumber(59),
    ItemNumber(146),
];

fn door(from: Place, way: Direction, to: Place, flags: DoorFlags) -> Door {
    Door {
        from,
        way,
        to: to.room(),
        names: "",
        flags,
        key: ItemNumber::NONE,
    }
}

/// A thief, or a thief who is a warrior as well, names somebody here or two rooms away.
#[test]
fn a_throw_here_or_two_rooms_away() {
    let mut server = rig();
    let closed = DoorFlags::ISDOOR.with(DoorFlags::CLOSED);
    let open = DoorFlags::default();
    let near = Place::Near.room();
    let here = Place::Here.room();
    let nowhere = RoomNumber::NOWHERE;
    let line = "throw dagger person1";
    for (place, exit, missing, landing) in [
        (Place::Here, Some(near), None, near),
        (Place::Here, None, None, here),
        (Place::Here, Some(nowhere), None, RoomNumber(4)),
        (Place::Here, Some(nowhere), Some(RoomNumber(4)), here),
        (Place::Here, Some(RoomNumber(9)), None, here),
        (Place::Beyond, Some(near), None, near),
    ] {
        let mut thief = somebody();
        thief.is_also(Class::Thief, 50);
        // Above the highest draw, so it leaves their hand whenever they can try.
        thief.knows = vec![(Skill::Throw, 102)];
        let other = Person {
            place,
            ..somebody()
        };
        let watches = Person {
            place: Place::Near,
            ..somebody()
        };
        let mut scene = in_a_field(vec![thief, other, watches]);
        scene.without = missing;
        if let Some(to) = exit {
            let lid = if place == Place::Here { closed } else { open };
            let north = door(Place::Here, Direction::North, Place::Near, lid);
            scene.doors.push(Door { to, ..north });
        }
        if place == Place::Beyond {
            for (from, way, to) in [
                (Place::Near, Direction::South, Place::Here),
                (Place::Near, Direction::North, Place::Beyond),
                (Place::Beyond, Direction::South, Place::Near),
            ] {
                scene.doors.push(door(from, way, to, open));
            }
        }
        scene.things = vec![Thing::new(At::Carried(0), ARROWS[0])];
        for warrior in [false, true] {
            if warrior {
                scene.people[0].is_also(Class::Warrior, 1);
            }
            let (seen, _) = scene.server_reads(&mut server, line, 1);
            let says = |part: &str| {
                let mut all = seen.events.iter();
                all.any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(part)))
            };
            let far = "You can only throw into adjacent rooms.";
            assert_eq!(says(far), warrior, "{scene:#?}: {:?}", seen.events);
            assert_eq!(says("Your attempt falls short"), !warrior, "{scene:#?}");
            let at = if warrior { [-1, 0] } else { [-2, landing.0] };
            assert_eq!(seen.things[0].at, at, "{scene:#?}");
        }
    }
}
