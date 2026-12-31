//! Enforest and inferno, which several cast together, and what becomes of the rooms: `game::spells::together`
//! must do what the server does, whoever comes, goes or casts again meanwhile. The server ends here if it uses
//! memory that is not its own, as it did for both: patches 0339 and 0340.

use conformance::together::{Side, Step, Together};
use game::skills::Skill;

use super::looking::{careful, text_for};
use super::*;

const ROOMS: usize = 3;
/// More than those for whom the server had room.
const MOST: usize = 14;
const ROOM_FOR: usize = 11;
const INDOORS: i64 = 1 << 3;
const DRUID: i64 = 1 << 5;

const ALONE: &str = "somebody waits";
const SPREAD: &str = "they have come together";
const AGAIN: &str = "somebody casts twice";
const GREW: &str = "a room becomes a forest";
const OVER: &str = "their time is over";
const BACK: &str = "a room is itself again";
const LEFT: &str = "a room is itself again when somebody goes";
const CHANGED: &str = "a god changes a forest";
const MANY: &str = "more druids than there was room for";
const FIRE: &str = "somebody names whoever waits for the fire";
const OUTCOMES: [&str; 10] = [
    ALONE, SPREAD, AGAIN, GREW, OVER, BACK, LEFT, CHANGED, MANY, FIRE,
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    steps: Vec<Step>,
}

/// Of the classes that an inferno wants, or druids of about the level that it takes. The magic of the low ones
/// lasts for 40 pulses or for none.
fn some_person(g: &mut Source, number: usize) -> Character {
    Character {
        classes: *g.pick(&[DRUID, DRUID, 1, 2, 1 << 6]),
        level: *g.pick(&[1, 22, 23, 24, 24, 24, 26, 33]),
        sex: g.int(0..=2),
        trust: i64::from(g.bool_with(0.05)),
        ..somebody(&format!("Druid{}", (b'a' + number as u8) as char))
    }
}

fn some_step(g: &mut Source, people: usize, spell: Skill) -> Step {
    let who = g.int(0..=people as i64 - 1) as usize;
    let room = g.int(0..=ROOMS as i64 - 1) as usize;
    match g.int(0..20) {
        0..8 => Step::Casts(spell, who),
        8..11 => Step::Comes(who, room),
        11 => Step::Goes(who),
        12 => Step::IsIndoors(room, g.bool()),
        _ => Step::Pulses(*g.pick(&[1, 1, 1, 2, 38, 39, 40, 41, 80])),
    }
}

fn some_case(g: &mut Source) -> Case {
    let people = g.pick(&[2, 3, 4, 5, MOST]).to_owned();
    let mut scene = scene((0..people).map(|number| some_person(g, number)).collect());
    scene.land.items.clear();
    let ground = |g: &mut Source| Room {
        flags: if g.bool() { INDOORS } else { 0 },
        sector: g.int(0..=5),
        ..Room::default()
    };
    scene.land.rooms = (0..ROOMS).map(|_| ground(g)).collect();
    let spell = match g.bool_with(0.25) {
        true => Skill::Inferno,
        false => Skill::Enforest,
    };
    let mut steps: Vec<Step> = Vec::new();
    if people == MOST {
        steps.extend((0..people).map(|who| Step::Casts(spell, who)));
    }
    let more = g.int(4..=25);
    steps.extend((0..more).map(|_| some_step(g, people, spell)));
    // Whoever is gone does nothing any more.
    let mut gone = Vec::new();
    steps.retain(|step| match *step {
        Step::Casts(_, who) | Step::Lays(who, _) | Step::Comes(who, _) => !gone.contains(&who),
        Step::Goes(who) => {
            let is_there = !gone.contains(&who);
            gone.push(who);
            is_there
        }
        Step::Pulses(_) | Step::Seconds(_) | Step::IsIndoors(..) => true,
    });
    Case { scene, steps }
}

/// A trap goes off on the clock, wherever the one who set it is. One set by somebody
/// who leaves is never heard of again. The same mortal can have several.
fn traps(server: &mut Server) {
    let mut scene = druids(3);
    scene.writing.push(1);
    server.lay_out(&scene);
    let mut ours = Together::new(&scene);
    let mut step = |step| {
        let theirs = server.does(step);
        assert!(ours.does(step) == theirs, "{step:?}");
        theirs
    };
    for arg in ["", "Fire", "f", "poison "] {
        let events = step(Step::Lays(0, arg));
        assert!(text_for(0, &events).contains("pick a trap type"));
    }
    for kind in ["fire", "sleep", "poison"] {
        let events = step(Step::Lays(0, kind));
        assert!(text_for(0, &events).contains("You carefully lay"));
        assert!(text_for(1, &events).contains("You glimpse Druida"));
    }
    step(Step::Lays(2, "  poison"));
    step(Step::Comes(0, 1));
    step(Step::Goes(2));
    assert!(step(Step::Pulses(80)).is_empty());
    assert!(step(Step::Seconds(7)).is_empty());
    for (after, kind) in [(1, "poison"), (2, "sleep"), (2, "fire")] {
        let events = step(Step::Seconds(after));
        assert_eq!(events.len(), 1);
        assert_eq!(
            text_for(0, &events),
            format!("Your {kind} trap goes off...\n\r")
        );
    }
    assert!(step(Step::Seconds(40)).is_empty());
}

/// Both preparations last until the first pulse away. A return before that
/// pulse still counts, even after the spell has renewed twice.
fn waiting(server: &mut Server) {
    for (spell, together) in [
        (Skill::Enforest, "You now will convert"),
        (Skill::Inferno, "Casters are:\nDruida\n"),
    ] {
        for away in [false, true] {
            let scene = druids(2);
            server.lay_out(&scene);
            let mut ours = Together::new(&scene);
            let mut step = |step| {
                let theirs = server.does(step);
                assert_eq!(ours.does(step), theirs, "{spell:?} {step:?}");
                theirs
            };
            step(Step::Casts(spell, 0));
            step(Step::Pulses(2));
            step(Step::Comes(0, 1));
            if away {
                step(Step::Pulses(1));
            }
            step(Step::Comes(0, 0));
            let read = text_for(1, &step(Step::Casts(spell, 1)));
            assert_eq!(read.contains(together), !away, "{spell:?} {read}");
            step(Step::Goes(1));
            step(Step::Goes(0));
        }
    }
}

/// Whatever the two do, what was a forest by magic alone is none when all have gone.
#[test]
fn spells_for_several_go_on_as_in_the_server() {
    const FOREST: i64 = 3;
    let mut server = careful();
    traps(&mut server);
    waiting(&mut server);
    reaches(&OUTCOMES, 400, some_case, |case| {
        server.lay_out(&case.scene);
        let mut ours = Together::new(&case.scene);
        let own: Vec<i64> = case
            .scene
            .land
            .rooms
            .iter()
            .map(|room| room.sector)
            .collect();
        let people = 0..case.scene.land.characters.len();
        let has_gone = |who: &usize| case.steps.contains(&Step::Goes(*who));
        let rest = people.filter(|who| !has_gone(who)).map(Step::Goes);
        let mut before = server.grounds();
        for step in case.steps.iter().copied().chain(rest) {
            let theirs = server.does(step);
            assert_eq!(ours.does(step), theirs, "{step:?}");
            let now = server.grounds();
            assert_eq!(ours.grounds(), now, "{step:?}");

            let read = |text: &str| {
                let read = theirs.iter().filter(|event| match event {
                    Event::Read(_, read) => String::from_utf8_lossy(read.as_bytes()).contains(text),
                    _ => false,
                });
                read.count()
            };
            let reads = |text: &str| read(text) > 0;
            cover(reads("Waiting for another"), ALONE);
            cover(reads("You now will convert"), SPREAD);
            cover(read("You now will convert") > ROOM_FOR, MANY);
            cover(reads("already cast that spell"), AGAIN);
            cover(reads("has run out"), OVER);
            cover(reads("Casters are:"), FIRE);
            let is_back = reads("suddenly returns back");
            cover(is_back && matches!(step, Step::Pulses(_)), BACK);
            cover(is_back && matches!(step, Step::Goes(_)), LEFT);
            let grew = |room: usize| own[room] != FOREST && now[room].0 == FOREST;
            cover((0..ROOMS).any(grew), GREW);
            let is_changed = |room: usize| grew(room) && now[room].1 != before[room].1;
            let by_a_god = matches!(step, Step::IsIndoors(..));
            cover(by_a_god && (0..ROOMS).any(is_changed), CHANGED);
            before = now;
        }
        let last: Vec<i64> = before.iter().map(|(sector, _)| *sector).collect();
        assert_eq!(last, own, "a room stays what it was not");
    });
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "telling::together::spells_for_several_go_on_as_in_the_server";
    let timers = [
        "fire trap",
        "poison trap",
        "sleep trap",
        "enforest goes on",
        "enforest is held",
        "enforest ends",
        "enforest is cut short",
        "inferno",
    ];
    let obs: Vec<_> = timers
        .iter()
        .map(|name| {
            Observation::paired(
                "timer",
                *name,
                TEST,
                format!("timer:{name}"),
                "group_spell_pulse",
                "sectors_and_reads_matched",
                "sectors_and_reads_matched",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// Three rooms, and so many druids in the first who are good enough for both spells.
fn druids(number: usize) -> Scene {
    let druid = |number| Character {
        classes: DRUID,
        level: 33,
        ..somebody(&format!("Druid{}", (b'a' + number as u8) as char))
    };
    let mut scene = scene((0..number).map(druid).collect());
    scene.land.items.clear();
    scene.land.rooms = vec![Room::default(); ROOMS];
    scene
}

/// The server had room for ten of them besides whoever casts it, and wrote the eleventh behind that.
#[test]
fn twelve_druids_can_make_forests_together() {
    let mut server = careful();
    server.lay_out(&druids(MOST));
    for who in 0..MOST {
        let events = server.does(Step::Casts(Skill::Enforest, who));
        let read = text_for(who, &events);
        let says = match who {
            0 => "Waiting for another druid",
            _ => "You now will convert",
        };
        assert!(read.contains(says), "{who}: {read}");
    }
}

/// Nobody had the first place any more, and the server took a name from what lay in its memory there.
#[test]
fn an_inferno_names_only_who_is_there() {
    let mut server = careful();
    server.lay_out(&druids(2));
    for (who, names) in [(0, ""), (0, "Druida\n"), (1, "Druida\n")] {
        let events = server.does(Step::Casts(Skill::Inferno, who));
        let read = text_for(who, &events);
        let named = read
            .split_once("Casters are:\n")
            .map_or("", |(_, rest)| rest);
        assert!(named.starts_with(names), "{who}: {read}");
        assert_eq!(
            named.matches("Druid").count(),
            names.lines().count(),
            "{read}"
        );
    }
}
