//! What breaks of the things that somebody has, and what is left of them: `game::scraps` beside the
//! server's own `DamageStuff` and `MakeScrap`.

use conformance::spells::{At, Body, Event, Kinds, Person, Place, Scene, Seen, Thing, ThingAfter};
use conformance::world::Seeded;
use ephyra::Source;
use game::fight::{Breath, Means, Strike};
use game::random::Random;
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::{Code as _, ItemKind};
use game::world::flags::{ItemFlags, RoomFlags};
use game::world::live::Duels;
use game::world::number::ItemNumber;
use game::world::template::Effect;

use crate::spells::{in_a_field, person, rarely, rig, somebody};
use crate::{cover, reaches};

/// Scraps are of no kind of the files, and this is in the last of their values.
const SCRAPS: i64 = 5;

fn number(g: &mut Source, kinds: &[ItemKind]) -> ItemNumber {
    let kind = *g.pick(kinds);
    let all = Kinds::All.known().items.iter();
    let all: Vec<_> = all.filter(|one| one.kind == kind.into()).collect();
    g.pick(&all).number
}

/// Six things in the files are of none.
fn of_no_kind() -> Vec<ItemNumber> {
    let all = Kinds::All.known().items.iter();
    let of_none = all.filter(|one| one.kind.known().is_none());
    of_none.map(|one| one.number).collect()
}

/// Somebody has it on, carries it, or has it in something else that they have.
fn some_thing(g: &mut Source, before: &[Thing]) -> Thing {
    let is_bag = |thing: &Thing| {
        let kind = Kinds::All.known().items.find(thing.number);
        kind.is_some_and(|kind| kind.kind == ItemKind::Container.into())
    };
    let bags: Vec<usize> = (0..before.len()).filter(|n| is_bag(&before[*n])).collect();
    let at = match g.weighted(&[(3, 0), (2, 1), (4, 2)]) {
        2 if !bags.is_empty() => At::Inside(*g.pick(&bags)),
        1 => At::Carried(0),
        _ => At::Worn(0, *g.pick(&Slot::ALL)),
    };
    let is_taken = matches!(at, At::Worn(..)) && before.iter().any(|other| other.at == at);
    let at = if is_taken { At::Carried(0) } else { at };
    let number = match g.weighted(&[(1, 0), (5, 1), (4, 2), (1, 3)]) {
        0 => ItemNumber::NONE,
        3 => *g.pick(&of_no_kind()),
        1 => number(g, &[ItemKind::Container]),
        _ => number(g, ItemKind::ALL),
    };
    let mut thing = Thing::new(at, number);
    for (flag, one_in) in [
        (ItemFlags::BRITTLE, 4),
        (ItemFlags::HARDEN, 6),
        (ItemFlags::INVISIBLE, 6),
    ] {
        if rarely(g, one_in) {
            thing.flags = thing.flags.with(flag);
        }
    }
    if rarely(g, 4) {
        // `APPLY_SAVING_SPELL` and `APPLY_SAVE_ALL`.
        let on = *g.pick(&[24, 25]);
        thing.effects[g.int(0..5)] = Effect {
            on,
            by: *g.pick(&[-20, -4, 3, 20]),
        };
    }
    thing
}

fn some_means(g: &mut Source) -> Means {
    match g.int(0..4) {
        0 | 1 => Means::Strike(*g.pick(&Strike::ALL)),
        2 => Means::Breath(*g.pick(&[
            Breath::Fire,
            Breath::PoisonGas,
            Breath::Frost,
            Breath::Acid,
            Breath::Lightning,
        ])),
        _ => Means::Skill(*g.pick(&[
            Skill::Fireball,
            Skill::LavaStorm,
            Skill::CallLightning,
            Skill::AcidRain,
            Skill::AcidBlast,
            Skill::HarmfulTouch,
        ])),
    }
}

fn some_case(g: &mut Source) -> (Scene, Means, i32, Duels, u64) {
    let whose = Person {
        body: *g.pick(&[Body::Player, Body::Monster]),
        ..somebody()
    };
    let watcher = Person {
        place: Place::Here,
        ..person(g, std::slice::from_ref(&whose))
    };
    let mut scene = in_a_field(vec![whose, watcher]);
    scene.kinds = Kinds::All;
    if rarely(g, 20) {
        scene.flags = scene.flags.with(RoomFlags::ARENA);
    }
    for _ in 0..g.int(4..16) {
        let thing = some_thing(g, &scene.things);
        scene.things.push(thing);
    }
    // Three times in four nothing happens at all: few of these are enough.
    let seed: u64 = g.int(0..u64::MAX / 2);
    let seed = match rarely(g, 10) {
        true => seed,
        false => (seed..)
            .find(|seed| Seeded::new(*seed).percent() < 25)
            .unwrap(),
    };
    let damage = *g.pick(&[-1, 0, 5, 6, 10, 11, 15, 16, 20, 21, 30, 31, 400]);
    // Nothing breaks as long as murder is free for all.
    let duels = match rarely(g, 20) {
        true => Duels::Everybody,
        false => Duels::Off,
    };
    // A blow hits one place, and seldom finds something there that breaks.
    if rarely(g, 16) {
        for slot in Slot::ALL {
            let at = At::Worn(0, slot);
            if scene.things.iter().all(|other| other.at != at) {
                scene.things.push(Thing::new(at, number(g, ItemKind::ALL)));
            }
        }
        let worn = |thing: &&mut Thing| matches!(thing.at, At::Worn(..));
        for thing in scene.things.iter_mut().filter(worn) {
            thing.flags = thing.flags.with(ItemFlags::BRITTLE);
        }
        let strike = *g.pick(&[Strike::Crush, Strike::Pound, Strike::Smite]);
        return (scene, Means::Strike(strike), 400, duels, seed);
    }
    (scene, some_means(g), damage, duels, seed)
}

fn reads(seen: &Seen, what: &str) -> bool {
    (seen.events.iter())
        .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(what)))
}

/// It had room for 32 things, and somebody who has something in each place has more. It wrote behind its list
/// then, and what became of that was chance.
#[test]
fn a_driver_ends_where_a_list_is_full() {
    let mut scene = in_a_field(vec![somebody()]);
    let bread = Thing::new(At::Carried(0), ItemNumber(3010));
    let mut suffers = |things| {
        scene.things = vec![bread.clone(); things];
        let suffers =
            || scene.server_suffers(&mut rig(), Means::Strike(Strike::Hit), 0, Duels::Off, 1);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(suffers))
    };
    assert!(suffers(64).is_ok());
    let why = suffers(65).unwrap_err();
    let why = why.downcast_ref::<String>().unwrap();
    assert!(why.contains("index 64 out of bounds"), "{why}");
}

#[test]
fn what_breaks_is_what_breaks_in_the_server() {
    let mut server = rig();
    // Where there are no scraps, everything stays accounted for.
    let mut room = in_a_field(vec![somebody()]);
    room.kinds = Kinds::None;
    for at in [At::Worn(0, Slot::Shield), At::Carried(0)] {
        room.things.push(Thing {
            flags: ItemFlags::BRITTLE,
            ..Thing::new(at, conformance::spells::CORPSE)
        });
    }
    // The sound apple falls. The other one breaks too, but there
    // are no scraps for it either. It came out of the worn bag last.
    for flags in [ItemFlags::BRITTLE, ItemFlags::HARDEN] {
        room.things.push(Thing {
            flags,
            ..Thing::new(At::Inside(0), ItemNumber(544))
        });
    }
    let seed = (0..100)
        .find(|seed| Seeded::new(*seed).percent() < 25)
        .unwrap();
    let how = Means::Breath(Breath::Acid);
    let (theirs, _) = room.server_suffers(&mut server, how, 50, Duels::Off, seed);
    let [worn, carried, brittle, sound] = &theirs.things[..] else {
        panic!("one of the four items is missing");
    };
    assert_eq!(sound.at, [-2, Place::Here.room().0]);
    for (item, behind) in [(brittle, 0), (worn, 1), (carried, 2)] {
        assert_eq!((item.at, item.behind), ([-1, 0], behind));
    }
    let notices = theirs
        .events
        .iter()
        .filter(|e| matches!(e, Event::Logged(text) if text.contains("Object (V) 30 ")));
    assert_eq!(notices.count(), 3);
    let ours = room.ours_suffers(how, 50, Duels::Off, seed);
    assert!(
        theirs == ours,
        "different consequences for the same belongings"
    );

    // The number survives only in a save. Even brittle belongings
    // of this kind stay where they were when the acid reaches them.
    let mut old = in_a_field(vec![somebody()]);
    let missing = ItemNumber(32767);
    assert!(Kinds::All.known().items.find(missing).is_none());
    for at in [At::Worn(0, Slot::Shield), At::Carried(0)] {
        old.things.push(Thing {
            number: missing,
            flags: ItemFlags::BRITTLE,
            ..Thing::new(at, ItemNumber::NONE)
        });
    }
    let (theirs, _) = old.server_suffers(&mut server, how, 50, Duels::Off, seed);
    let [worn, carried] = &theirs.things[..] else {
        panic!("acid took a thing without an entry");
    };
    assert_eq!(worn.at, [Slot::Shield.number() as i64, 0]);
    assert_eq!(carried.at, [-1, 0]);
    assert_eq!((worn.number, carried.number), (32767, 32767));
    assert_eq!(old.ours_suffers(how, 50, Duels::Off, seed), theirs);

    let outcomes = [
        "nothing happens",
        "burned",
        "electrified",
        "crushed",
        "corroded",
        "a bag spills",
        "something of it stays whole",
        "scraps",
        "something of no kind",
        "murder is free for all",
    ];
    reaches(
        &outcomes,
        1000,
        some_case,
        move |(scene, with, damage, duels, seed)| {
            let (theirs, _) = scene.server_suffers(&mut server, with, damage, duels, seed);
            let ours = scene.ours_suffers(with, damage, duels, seed);
            cover(theirs.events.is_empty(), "nothing happens");
            let breaks_else = |scene: &Scene| {
                let ours = scene.ours_suffers(with, damage, Duels::Off, seed);
                !ours.events.is_empty()
            };
            cover(
                duels == Duels::Everybody && breaks_else(&scene),
                "murder is free for all",
            );
            for how in ["burned", "electrified", "crushed", "corroded"] {
                cover(reads(&theirs, how), how);
            }
            cover(reads(&theirs, "spill out."), "a bag spills");
            cover(
                reads(&theirs, "falls to the ground.\n"),
                "something of it stays whole",
            );
            let are_scraps = |thing: &ThingAfter| {
                thing.number < 0 && thing.values[3] == SCRAPS && thing.hours > 0
            };
            cover(theirs.things.iter().any(are_scraps), "scraps");
            let all = of_no_kind();
            let is_one = scene.things.iter().any(|thing| all.contains(&thing.number));
            cover(is_one && !theirs.events.is_empty(), "something of no kind");
            assert_eq!(ours, theirs);
        },
    );
}
