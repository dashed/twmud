//! `throw`, `fire` and `notch`: whom somebody can reach in the rooms ahead, what everybody on the way reads, and
//! where the thing is then. `game::skills::afar` and `game::wearing` must do as skills.c and act.obj1.c do
//! (`drive/spells.c`). What it does to whom it reaches is in `blows::afar`.

use conformance::drive::Program;
use conformance::spells::{
    At, Body, Door, Elsewhere, Event, Kinds, Person, Place, Scene, Seen, Thing,
};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{AffectFlags, DoorFlags, ItemFlags, RoomFlags, WearFlags};
use game::world::live::Slot;
use game::world::number::{Direction, ItemNumber, RoomNumber};
use rules::position::Position;

use crate::feats::user;
use crate::spells::{SATED, in_a_field, person, rarely, rig, somebody};
use crate::{cover, reaches};

/// Require each outcome in the kind of encounter that produces it regularly. Both comparisons still
/// check every message and the final state, including outcomes that are rare in that encounter.
struct Messages {
    own: &'static [&'static str],
    others: &'static [&'static str],
}

const IN_A_CROWD: Messages = Messages {
    own: &[
        "Throw what at whom?",
        "You can't throw what you don't have.",
        "There's nobody around by that name.",
        "You must be using a projectile weapon to fire.",
        "You must wield the projectile weapon you want to load.",
        "You aren't strong enough to draw such a mighty weapon.",
        "You don't seem to have that.",
        "You load ",
        "You are zapped by ",
    ],
    others: &[" loads "],
};

const ON_THE_RANGE: Messages = Messages {
    own: &[
        "There's noboody around by that name.",
        "You can only throw into adjacent rooms.",
        "You cant throw that.",
        "You can't throw into a peaceful room.",
        "You throw ",
        "You try to throw ",
        "Fire at whom?",
        " is not loaded.",
        "You can only fire at distant targets.",
        "You can't fire into a peaceful room.",
        "You fire ",
        "You try to fire but clumsily drop ",
        "Your attempt falls short of your target.",
        " hits the ground and snaps.",
        " hits the ground.",
        "You first unload ",
        "Your hands are to full to unload.",
        "You must specify the projectile to load!",
        " is not a valid missile.",
        "You can't load ",
    ],
    others: &[
        " throws ",
        " tries to throw ",
        " fires ",
        " tries to fire but clumsily drops ",
        "'s attempt falls short of ",
        " flies by!",
        " hits the ground and snaps.",
        " hits the ground.",
        " unloads ",
    ],
};

const HAPPENS: [&str; 4] = [
    "it is thrown next door",
    "it is shot next door",
    "it is shot two rooms away",
    "a warrior is refused a throw within the room",
];

/// The first of its kind that the shipped file has.
const BOW: ItemNumber = ItemNumber(55);
const SWORD: ItemNumber = ItemNumber(4);
const ARROWS: [ItemNumber; 4] = [
    ItemNumber(58),
    ItemNumber(57),
    ItemNumber(59),
    ItemNumber(146),
];

/// Which bow and which arrow are for each other.
const CALIBERS: [i32; 2] = [1, 5];

fn words_for(number: ItemNumber) -> Vec<String> {
    let kind = Kinds::All.known().items.find(number).unwrap();
    let name = String::from_utf8(kind.name.as_bytes().to_vec()).unwrap();
    name.split_whitespace().map(str::to_owned).collect()
}

/// All that can be thrown of what is in the game here.
fn thrown() -> Vec<ItemNumber> {
    let kinds = Kinds::Some.known().items.iter();
    let thrown = kinds.filter(|kind| kind.wear.has(WearFlags::THROW));
    thrown.map(|kind| kind.number).collect()
}

fn arrow(g: &mut Source, at: At) -> Thing {
    let mut arrow = Thing::new(at, *g.pick(&ARROWS));
    let breaks = *g.pick(&[0, 1, 50, 99, 100, 101]);
    arrow.values = [breaks, g.int(0..5), 0, *g.weighted(&[(3, 1), (1, 5)])];
    for (flag, one_in) in [
        (ItemFlags::INVISIBLE, 12),
        // It zaps whoever is so.
        (ItemFlags::ANTI_GOOD, 8),
        (ItemFlags::ANTI_NEUTRAL, 8),
        (ItemFlags::ANTI_EVIL, 8),
    ] {
        if rarely(g, one_in) {
            arrow.flags = arrow.flags.with(flag);
        }
    }
    arrow
}

/// Three rooms behind each other, and one of another zone at the side.
fn doors(g: &mut Source, ahead: Direction) -> Vec<Door> {
    let side = Direction::ALL[(ahead as usize + 1) % 6];
    let mut doors = Vec::new();
    for (from, way, to) in [
        (Place::Here, ahead, Place::Near),
        (Place::Near, ahead, Place::Beyond),
        (Place::Here, side, Place::Far),
    ] {
        if rarely(g, 12) {
            continue;
        }
        let lid = |g: &mut Source| match g.weighted(&[(10, 0), (2, 1), (1, 2)]) {
            0 => DoorFlags::default(),
            1 => DoorFlags::ISDOOR,
            _ => DoorFlags::ISDOOR.with(DoorFlags::CLOSED),
        };
        doors.push(door(from, way, to, lid(g)));
        // Without a way back nobody sees through.
        if !rarely(g, 12) {
            doors.push(door(to, way.opposite(), from, lid(g)));
        }
    }
    doors
}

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

/// Nothing keeps the first one from it, but for the odds.
fn may_shoot(g: &mut Source, scene: &mut Scene, skill: Skill, with: &mut Vec<Thing>) {
    if skill == Skill::Throw {
        // A thrown thing goes no further, and a sword is not made for it.
        scene.people[1].place = Place::Near;
        let thing = *g.weighted(&[(4, ARROWS[0]), (1, SWORD)]);
        with.push(Thing::new(At::Carried(0), thing));
    }
    let shooter = &mut scene.people[0];
    shooter.position = Position::Standing;
    shooter.affected = AffectFlags::default();
    // Nothing makes a monster of a kind hungry.
    if !matches!(shooter.body, Body::OfKind(_)) {
        shooter.conditions = SATED;
    }
    shooter.under.clear();
    shooter.knows = vec![(skill, *g.weighted(&[(3, 100), (1, 50), (1, 1)]))];
    let other = &mut scene.people[1];
    other.affected = AffectFlags::default();
    if other.place == Place::Far {
        other.place = Place::Beyond;
    }
    for door in &mut scene.doors {
        door.flags = DoorFlags::default();
    }
    for thing in with {
        thing.flags = ItemFlags::default();
    }
}

/// A shortbow reaches the second room. A blowgun reaches the first, where someone sees its needle fall.
fn ready(g: &mut Source, ahead: Direction, command: &str) -> (Scene, String, u64) {
    let mut ranger = somebody();
    ranger.is_also(Class::Ranger, g.int(10..126));
    ranger.knows = vec![(Skill::Archery, 100)];
    let mut scene = in_a_field(vec![ranger]);
    let thing = |number, at| {
        let mut item = Thing::new(at, number);
        item.values = Kinds::All.known().items.find(number).unwrap().values;
        item
    };
    let blowgun = (ItemNumber(6814), ItemNumber(6815));
    let (to, pair) = if command == "notch" {
        (Place::Here, blowgun)
    } else {
        *g.weighted(&[
            (1, (Place::Near, blowgun)),
            (4, (Place::Beyond, blowgun)),
            (1, (Place::Beyond, (BOW, ARROWS[1]))),
        ])
    };
    scene.people.push(Person {
        place: to,
        ..somebody()
    });
    let mut weapon = thing(pair.0, At::Worn(0, Slot::Wielded));
    let mut missile = thing(pair.1, At::Worn(0, Slot::Loaded));
    let line = if command == "notch" {
        missile.at = At::Carried(0);
        missile.flags = ItemFlags::ANTI_NEUTRAL;
        "notch needle"
    } else {
        // The Hall of Mirrors has two rooms like this. A second sighting can be the same person.
        let again = to == Place::Near && g.bool();
        let next = if again { Place::Here } else { Place::Beyond };
        for (from, to) in [(Place::Here, Place::Near), (Place::Near, next)] {
            let open = DoorFlags::default();
            scene.doors.push(door(from, ahead, to, open));
            scene.doors.push(door(to, ahead.opposite(), from, open));
        }
        if to == Place::Beyond && pair == blowgun && rarely(g, 3) {
            // Saved values can give a weapon zero range. None in the file has it.
            weapon.values[2] = 0;
            missile.values[0] = *g.pick(&[0, 101]);
        } else {
            scene.people.push(somebody());
            scene.people.push(Person {
                place: Place::Near,
                ..somebody()
            });
        }
        if again {
            "fire 2.person1"
        } else {
            "fire person1"
        }
    };
    scene.things = vec![weapon, missile];
    (scene, line.to_owned(), g.int(0..u64::MAX))
}

fn scene(g: &mut Source) -> (Scene, String, u64) {
    let command = *g.pick(&["throw", "fire", "notch"]);
    let skill = match command {
        "throw" => Skill::Throw,
        _ => Skill::Archery,
    };
    let ahead = *g.pick(&Direction::ALL);
    if command == "throw" && rarely(g, 12) {
        let mut warrior = somebody();
        warrior.is_also(Class::Warrior, 50);
        warrior.knows = vec![(Skill::Throw, 100)];
        let mut scene = in_a_field(vec![warrior, somebody()]);
        scene.things.push(Thing::new(At::Carried(0), ARROWS[0]));
        return (scene, "throw dagger person1".to_owned(), g.int(0..u64::MAX));
    }
    if (command == "fire" && rarely(g, 3)) || (command == "notch" && rarely(g, 10)) {
        return ready(g, ahead, command);
    }
    let mut people = vec![user(g, skill)];
    for _ in 0..g.int(1..5) {
        let place = *g.weighted(&[
            (2, Place::Here),
            (4, Place::Near),
            (3, Place::Beyond),
            (1, Place::Far),
        ]);
        let other = Person {
            place,
            ..person(g, &people)
        };
        // Nobody follows somebody into another room before anything has happened.
        people.push(Person {
            follows: other
                .follows
                .filter(|leader| people[*leader].place == place),
            hit_points: other.hit_points.max(1),
            ..other
        });
    }
    let peace = |g: &mut Source| match rarely(g, 5) {
        true => RoomFlags::PEACEFUL,
        false => RoomFlags::default(),
    };
    let elsewhere = |g: &mut Source, place: Place| Elsewhere {
        number: place.room(),
        sector: Sector::Field,
        flags: peace(g),
        most: 0,
    };
    let mut scene = in_a_field(people);
    scene.rooms = [Place::Near, Place::Beyond, Place::Far]
        .map(|place| elsewhere(g, place))
        .into();
    scene.doors = doors(g, ahead);
    scene.is_dark = rarely(g, 12);

    let mut has = Vec::new();
    if !rarely(g, 8) {
        let weapon = *g.weighted(&[(6, BOW), (1, SWORD)]);
        let mut weapon = Thing::new(At::Worn(0, Slot::Wielded), weapon);
        let caliber = *g.pick(&CALIBERS);
        weapon.values = [
            g.int(0..20),
            0,
            *g.weighted(&[(1, 0), (3, 1), (4, 2)]),
            caliber,
        ];
        has.push(weapon);
    }
    if g.bool() || command == "fire" && !rarely(g, 4) {
        has.push(arrow(g, At::Worn(0, Slot::Loaded)));
    }
    for _ in 0..g.int(0..4) {
        has.push(match g.weighted(&[(4, 0), (3, 1), (1, 2)]) {
            0 => arrow(g, At::Carried(0)),
            1 => Thing::new(At::Carried(0), *g.pick(&thrown())),
            _ => Thing::new(At::Carried(0), SWORD),
        });
    }
    if command == "notch" && rarely(g, 6) {
        // So many somebody can carry who is weak and has learned little.
        let is = &mut scene.people[0];
        if is.body == Body::Player {
            is.abilities[3] = 3;
            for level in &mut is.classes.levels.0 {
                *level = (*level).min(1);
            }
        }
        let carried = has
            .iter()
            .filter(|thing| thing.at == At::Carried(0))
            .count();
        has.extend((carried..6).map(|_| arrow(g, At::Carried(0))));
    }
    let is_easy = g.bool();
    if is_easy {
        may_shoot(g, &mut scene, skill, &mut has);
        scene.people.push(somebody());
        scene.people[0].is_away = false;
        scene.is_dark = false;
    }
    let carried = has.iter().filter(|thing| thing.at == At::Carried(0));
    let mut carried: Vec<_> = carried.map(|thing| thing.number).collect();
    if is_easy && command == "throw" {
        carried.drain(..carried.len() - 1);
    }
    scene.things = has;

    let what = match carried.is_empty() || rarely(g, 12) {
        true => "xyzzy".to_owned(),
        false => {
            let number = *g.pick(&carried);
            g.pick(&words_for(number)).clone()
        }
    };
    let whom = match g.weighted(&[(12, 0), (3, 1), (1, 2)]) {
        0 => "person1".to_owned(),
        1 => format!("person{}", g.int(0..scene.people.len())),
        _ => "nobody".to_owned(),
    };
    let way = match g.weighted(&[(6, 0), (3, 1), (1, 2), (1, 3), (1, 4)]) {
        0 => String::new(),
        1 => ahead.name().to_owned(),
        2 => ahead.name()[..1].to_owned(),
        3 => g.pick(&Direction::ALL).name().to_owned(),
        _ => format!("{} now", ahead.name()),
    };
    let mut line = match command {
        "throw" => format!("throw {what} {whom} {way}"),
        "fire" => format!("fire {whom} {way}"),
        _ => format!("notch {what}"),
    };
    if rarely(g, 10) {
        line.truncate(command.len());
    } else if command == "throw" && rarely(g, 20) {
        line = format!("throw {what}");
    }
    (scene, line.trim_end().to_owned(), g.int(0..u64::MAX))
}

/// A clear line of sight with a witness. In a crowd
/// the first refusal usually hides the later checks, especially a full pack or a fumble.
fn at_the_range(g: &mut Source) -> (Scene, String, u64) {
    use Place::{Beyond, Here, Near};
    let mut archer = somebody();
    archer.is_also(Class::Ranger, g.int(20..100));
    archer.is_also(Class::Warrior, g.int(20..100));
    archer.knows = vec![(Skill::Throw, 100), (Skill::Archery, 100)];
    let mut scene = in_a_field(vec![archer, somebody(), somebody(), somebody()]);
    let ahead = *g.pick(&Direction::ALL);
    for (from, to) in [(Here, Near), (Near, Beyond)] {
        scene
            .doors
            .push(door(from, ahead, to, DoorFlags::default()));
        scene
            .doors
            .push(door(to, ahead.opposite(), from, DoorFlags::default()));
    }
    scene.people[1].place = Near;
    scene.people[3].place = Near;
    let mut bow = Thing::new(At::Worn(0, Slot::Wielded), BOW);
    bow.values = [0, 0, 2, 1];
    let mut arrow = Thing::new(At::Worn(0, Slot::Loaded), ARROWS[1]);
    arrow.values = [50, 1, 0, 1];
    let pack = At::Carried(0);
    let skill = &mut scene.people[0];
    let line = match g.int(0..=3) {
        0 => {
            scene.things.push(Thing::new(pack, ARROWS[0]));
            match g.int(0..=5) {
                0 => "throw dagger nobody east",
                1 => {
                    scene.things.push(Thing::new(pack, SWORD));
                    "throw sword person1"
                }
                2 => {
                    scene.rooms.push(peaceful_nearby());
                    "throw dagger person1"
                }
                3 => {
                    skill.knows = vec![(Skill::Throw, 1)];
                    "throw dagger person1"
                }
                4 => {
                    scene.people[1].place = Here;
                    "throw dagger person1"
                }
                _ => "throw dagger person1",
            }
        }
        1 => {
            scene.things = vec![bow, arrow];
            match g.int(0..=3) {
                0 => {
                    // With one level and three dexterity, six items fill the pack.
                    *skill = somebody();
                    skill.is_also(Class::Ranger, 1);
                    skill.abilities[3] = 3;
                    scene
                        .things
                        .extend((0..6).map(|_| Thing::new(pack, ARROWS[1])));
                    "notch arrow"
                }
                1 => {
                    scene.things.push(Thing::new(pack, SWORD));
                    "notch sword"
                }
                2 => {
                    scene.things[0].values[3] = 5;
                    "notch arrow"
                }
                _ => "notch",
            }
        }
        _ => {
            let mut loaded = true;
            let line = match g.int(0..=8) {
                0 => "fire",
                1 => {
                    loaded = false;
                    "fire person1"
                }
                2 => {
                    scene.people[1].place = Here;
                    "fire person1"
                }
                3 => {
                    scene.rooms.push(peaceful_nearby());
                    "fire person1"
                }
                4 => {
                    skill.knows = vec![(Skill::Archery, 1)];
                    "fire person1"
                }
                5 | 6 => {
                    // A zero range lets both archer and witness see the arrow land.
                    bow.values[2] = 0;
                    arrow.values[0] = *g.pick(&[0, 101]);
                    "fire person1"
                }
                7 => {
                    scene.people[1].place = Beyond;
                    "fire person1"
                }
                _ => "fire person1",
            };
            scene.things.push(bow);
            if loaded {
                scene.things.push(arrow);
            }
            line
        }
    };
    (scene, line.to_owned(), g.int(0..u64::MAX))
}

fn peaceful_nearby() -> Elsewhere {
    Elsewhere {
        number: Place::Near.room(),
        sector: Sector::Field,
        flags: RoomFlags::PEACEFUL,
        most: 0,
    }
}

impl Messages {
    fn outcomes(&self) -> Vec<String> {
        let own = self.own.iter().map(|text| (*text).to_owned());
        let others = self
            .others
            .iter()
            .map(|part| format!("somebody else reads {part}"));
        own.chain(others).collect()
    }

    fn compare(&self, server: &mut Program, scene: &Scene, line: &str, seed: u64) -> Seen {
        let (seen, _) = scene.server_reads(server, line, seed);
        assert_eq!(scene.ours_reads(line, seed), seen, "{line}");
        for event in &seen.events {
            if let Event::Reads { who, text } = event {
                if *who == 0 {
                    for &part in self.own {
                        cover(text.contains(part), part);
                    }
                } else {
                    for part in self.others {
                        if text.contains(part) {
                            cover(true, format!("somebody else reads {part}"));
                        }
                    }
                }
            }
        }
        seen
    }
}

fn notes(scene: &Scene, line: &str, seen: &Seen) {
    let is_thrown = line.starts_with("throw");
    let comes = seen.events.iter().find_map(|event| match event {
        Event::Reaches { rooms, .. } => Some(*rooms),
        _ => None,
    });
    let own = |part: &str| {
        let mut all = seen.events.iter();
        all.any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(part)))
    };
    let is_here = { scene.people.iter().enumerate().skip(1) }
        .any(|(who, one)| one.place == Place::Here && line.contains(&format!("person{who}")));
    let came = [
        is_thrown && comes == Some(1),
        !is_thrown && comes == Some(1),
        !is_thrown && comes == Some(2),
        is_here
            && scene.people[0].classes.set.has(Class::Warrior)
            && own("You can only throw into adjacent rooms."),
    ];
    for (outcome, came) in HAPPENS.into_iter().zip(came) {
        cover(came, outcome);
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
            assert_eq!(scene.ours_reads(line, 1), seen, "{scene:#?}");
            let says = |part: &str| {
                let mut all = seen.events.iter();
                all.any(
                    |event| matches!(event, Event::Reads { who: 0, text } if text.contains(part)),
                )
            };
            let far = "You can only throw into adjacent rooms.";
            assert_eq!(says(far), warrior, "{scene:#?}: {:?}", seen.events);
            assert_eq!(says("Your attempt falls short"), !warrior, "{scene:#?}");
            let at = if warrior { [-1, 0] } else { [-2, landing.0] };
            assert_eq!(seen.things[0].at, at, "{scene:#?}");
        }
    }
}

/// In a crowd, who can try, what they can load, and whom they can find by which words.
#[test]
fn what_can_be_fired_or_thrown_in_a_crowd() {
    let outcomes = IN_A_CROWD.outcomes();
    let outcomes: Vec<_> = outcomes.iter().map(String::as_str).collect();
    let mut server = rig();
    reaches(&outcomes, 5_000, scene, |(scene, line, seed)| {
        IN_A_CROWD.compare(&mut server, &scene, &line, seed);
    });
}

/// With a clear shot, who sees it on the way and where it lands.
#[test]
fn whatever_flies_comes_down_where_it_does_in_the_server() {
    let messages = ON_THE_RANGE.outcomes();
    let outcomes: Vec<_> = messages.iter().map(String::as_str).chain(HAPPENS).collect();
    let mut server = rig();
    reaches(&outcomes, 5_000, at_the_range, |(scene, line, seed)| {
        let seen = ON_THE_RANGE.compare(&mut server, &scene, &line, seed);
        notes(&scene, &line, &seen);
    });
}
