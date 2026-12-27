//! Rooms say whom they are for, and a step into one asks for that: `keeps_out` of compat/0281. Before
//! it each way into a room that is no step had rules of its own, or none.
//!
//! All of this happens in a hall with a way to a room of each kind. No magic leads anywhere else.

use std::fs;
use std::time::Duration;

use conformance::compile::Build;
use conformance::save::Save;
use conformance::server::{Client, QUICK, Server, World};
use game::class::Class;

use crate::game::{GOD, MORTAL, enter, lacks, magic, new_reports, person, shown, skilled, until};
use crate::sweep::edit;

/// A field with a way to each of [`ROOMS`], in the zone that is kept for quests.
const HALL: i32 = 49990;
const HERE: &str = "The hall of the test";
/// Who is there, what the room is like, and who may come: a mortal, a brother, a lesser god and a
/// great one.
const ROOMS: [(&str, &str, [bool; 4]); 4] = [
    ("propone", "4096 2", [false, false, true, true]), // IMMORT_RM
    ("proptwo", "262144 2", [false, true, false, false]), // BRUJAH_RM
    ("propthree", "8192 2", [false, false, false, true]), // GOD_RM
    ("propfour", "256 2 0", [false, false, true, true]), // TUNNEL, for one
];
/// The second of them.
const CRYPT: i32 = HALL + 2;
const WAYS: [&str; 4] = ["north", "east", "south", "west"];
/// Above the hall. It is indoors, and for everybody who fits in.
const HOUSE: i32 = HALL + 5;
const HOUSE_TITLE: &str = "The house of the test";
const UP: usize = 4;
const DOWN: usize = 5;

/// Longer than anything here takes.
const SOON: Duration = Duration::from_secs(20);

const BROTHER: &str = "propbrother";
const IS_BROTHER: i32 = 1 << 27; // PLR_BRUJAH
const IS_HUGE: i32 = 1 << 22; // ACT_HUGE

fn title(who: &str) -> String {
    format!("The room of {who}")
}

fn hall(label: &str) -> World {
    let room = |number: i32, title: &str, kind: &str, ways: &[(usize, i32)]| {
        let exits = ways.iter();
        let exits = exits.map(|(way, to)| format!("D{way}\n~\n~\n0 -1 {to}\n"));
        let exits: String = exits.collect();
        format!("#{number}\n{title}~\nGrass.\n~\n134 {kind}\n{exits}S\n")
    };
    let world = World::new(label);
    close_to_magic(&world);
    let ways = [0, 1, 2, 3, UP].map(|way| (way, HALL + 1 + way as i32));
    edit(&world, "tinyworld.wld", HALL, |_| {
        room(HALL, HERE, "0 2", &ways)
    });
    edit(&world, "tinyworld.wld", HOUSE, |_| {
        room(HOUSE, HOUSE_TITLE, "8 0", &[(DOWN, HALL)])
    });
    for ((who, kind, _), (way, number)) in ROOMS.iter().zip(ways) {
        let back = [((way + 2) % 4, HALL)];
        edit(&world, "tinyworld.wld", number, |_| {
            room(number, &title(who), kind, &back)
        });
    }
    world
}

/// Somebody who knows all that takes one elsewhere, and is at home in the crypt.
fn traveller(world: &World, name: &str, change: impl FnOnce(&mut Save)) {
    person(world, name, |save| {
        let classes = [
            Class::Mage,
            Class::Cleric,
            Class::Warrior,
            Class::Druid,
            Class::Psionicist,
        ];
        let set = classes.iter().map(|class| 1 << *class as usize).sum();
        skilled(save, set, 0..0, 70);
        for class in classes {
            let class = class as usize;
            (save.level[class], save.max_level[class]) = (70, 70);
        }
        (save.points.max_move, save.points.moves) = (900, 900);
        (save.trust, save.home, save.in_room) = (0, CRYPT, HALL);
        save.flags = if name == BROTHER { IS_BROTHER } else { 0 };
        // It is night now and then.
        save.objects = vec![magic("lamp", 1, [0, 0, -1, 0], 0)];
        change(save);
    });
}

fn start(world: &World, pace: u32) -> Server<'_> {
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, pace));
    assert!(server.wait_until_ready(), "{}", world.log());
    server
}

/// Somebody summons somebody else, until one comes or nobody may. It takes them off their feet, and
/// `god` sets them on these again. What they see then, if somebody has come.
fn summons(client: &mut Client, name: &str, whom: &str, god: &mut Client) -> Option<String> {
    let kept_out = "An unseen presence in the room stops you";
    let collapses = "You collapse!";
    for _ in 0..40 {
        client.send(format!("cast 'summon' {whom}"));
        // The last one comes once in a hundred times, however weak the other is.
        let ends = [kept_out, collapses, "You failed", "You lost", "It is rude"];
        let (which, _) = client.wait_for(&ends, SOON).expect("an answer");
        match which {
            0 => return None,
            1 => {
                shown(god, &format!("restore {name}"));
                return Some(shown(client, "look"));
            }
            _ => (),
        }
    }
    panic!("{name} cannot summon {whom}")
}

const WALKERS: [&str; 4] = [MORTAL, BROTHER, "propangel", GOD];

/// Each destination needs a resident for nature walk, and the tunnel must be full even for teleport.
fn from_hall(test: &str, check: impl FnOnce([Client; 4], &mut Vec<String>)) {
    let world = hall(test);
    for (n, (who, _, _)) in ROOMS.iter().enumerate() {
        person(&world, who, |save| save.in_room = HALL + 1 + n as i32);
    }
    for (name, trust) in WALKERS.into_iter().zip([0, 0, 1, 9]) {
        traveller(&world, name, |save| save.trust = trust);
    }
    let server = start(&world, QUICK);
    let _there = ROOMS.map(|(who, _, _)| enter(&server, who));
    let walkers = WALKERS.map(|who| enter(&server, who));
    let mut problems = Vec::new();
    check(walkers, &mut problems);
    server.stop();
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands(&format!("kept_out::{test}"));
    world.delete();
}

/// Whoever walks, uses nature walk or charges through a way comes into the same rooms. Nature walk
/// used to ask the wrong way round, keeping gods out of a room for gods and the brotherhood out of
/// its own, and letting everybody else in.
#[test]
fn magic_takes_nobody_where_they_may_not_walk() {
    from_hall(
        "magic_takes_nobody_where_they_may_not_walk",
        |mut walkers, problems| {
            for (place, (name, walker)) in WALKERS.iter().zip(&mut walkers).enumerate() {
                for (way, (who, _, may)) in ROOMS.iter().enumerate() {
                    let title = title(who);
                    let comes = [
                        WAYS[way].to_owned(),
                        format!("cast 'nature walk' {who}"),
                        format!("doorbash way {}", WAYS[way]),
                    ]
                    .map(|command| {
                        let refused = ["Who do you think", "ability", "no room", "force", "Alas"];
                        let is_there =
                            until(walker, &command, &[&[&title[..]], &refused[..]].concat());
                        let is_there = is_there.contains(&title);
                        if is_there {
                            shown(walker, WAYS[(way + 2) % 4]);
                        }
                        let look = shown(walker, "look");
                        assert!(look.contains(HERE), "{name}, {command}: {look}");
                        is_there
                    });
                    if comes != [may[place]; 3] {
                        problems.push(format!("{name}, to {who}: {comes:?}"));
                    }
                }
            }
        },
    );
}

/// A teleport asked nothing. Recall did not ask for the brotherhood, nor for the others in a group.
#[test]
fn teleport_and_recall_ask_who_may_enter() {
    from_hall(
        "teleport_and_recall_ask_who_may_enter",
        |mut walkers, problems| {
            // Of the six rooms to which magic leads at all, a mortal may be in two. That twelve teleports in
            // a row find these by chance comes to about once in 500,000 times.
            let [mortal, brother, ..] = &mut walkers;
            let rooms: Vec<String> = ROOMS.iter().map(|(who, _, _)| title(who)).collect();
            let mut anywhere: Vec<&str> = rooms.iter().map(String::as_str).collect();
            anywhere.extend([HERE, HOUSE_TITLE]);
            for _ in 0..12 {
                let said = until(mortal, "cast 'teleport'", &anywhere);
                if !said.contains(HERE) && !said.contains(HOUSE_TITLE) {
                    problems.push(format!("a teleport: {said}"));
                    break;
                }
            }
            if shown(mortal, "look").contains(HOUSE_TITLE) {
                shown(mortal, "down");
            }

            let stays = "An unknown force keeps you where you are.";
            let brothers = title(ROOMS[1].0);
            let said = until(mortal, "cast 'word of recall'", &[stays, &brothers]);
            problems.extend(lacks(stays, &said));
            shown(mortal, &format!("follow {BROTHER}"));
            // Whoever leads a group is not in it by themselves.
            for member in [BROTHER, MORTAL] {
                shown(brother, &format!("group {member}"));
            }
            until(brother, "cast 'group recall'", &[&brothers]);
            let said = shown(mortal, "look");
            problems.extend(lacks(stays, &said));
            problems.extend(lacks(HERE, &said));
        },
    );
}

/// Whoever is brought somewhere by somebody else is asked about, and not the one who brings them. A
/// brother in the crypt could summon a mortal, or open a gateway that let everybody in. Whoever
/// summoned an imp into a house could get the giant who stood beside it. Somebody huge gets into
/// no house, but always comes home.
#[test]
fn whoever_is_brought_may_be_there() {
    const GIANT: i32 = 5110;
    const IMP: i32 = 5111;
    const STAYS: i32 = 1 << 1; // ACT_SENTINEL
    const OGRE: i32 = 61; // whose shape one can have
    const TREANT: &str = "proptreant";
    let world = hall("brought");
    for (monster, name, flags) in [(GIANT, "giant", IS_HUGE), (IMP, "imp", 0)] {
        edit(&world, "tinyworld.mob", monster, |_| {
            format!(
                "#{monster}\nprop{name}~\na prop{name}~\nA prop{name} is here.\n~\n\
                 Nobody looks at it.\n~\n{} 0 0 A 1\n1 20 10 1 1d1+0\n-1 0 1 0\n8 8 1 0 0 0\n",
                flags | STAYS
            )
        });
    }
    edit(&world, "tinyworld.mob", OGRE, |ogre| {
        ogre.replace("\n65536 0 0 A", &format!("\n{} 0 0 A", IS_HUGE | 65536))
    });
    traveller(&world, MORTAL, |_| {});
    traveller(&world, BROTHER, |save| save.in_room = CRYPT);
    traveller(&world, TREANT, |save| {
        save.home = HOUSE;
        save.objects.push(magic("potion", 10, [50, 42, -1, -1], -1)); // word of recall
    });
    traveller(&world, GOD, |save| {
        (save.trust, save.in_room) = (9, HOUSE);
        save.god_info = [1, -1];
    });
    // A summon can take several attempts. Run the same pulses sooner so
    // even a long sequence of attempts fits the time for a comparison.
    let server = start(&world, QUICK / 4);
    let [mut mortal, mut brother, mut god] = [MORTAL, BROTHER, GOD].map(|who| enter(&server, who));
    let mut problems = Vec::new();

    if let Some(there) = summons(&mut brother, BROTHER, MORTAL, &mut god) {
        problems.push(format!("a mortal in the crypt: {there}"));
        shown(&mut mortal, WAYS[3]);
    }

    let opens = "a dimensional gateway appears";
    until(&mut brother, &format!("lgate {MORTAL}"), &[opens]);
    let (refused, crypt) = ("keeps you out of the gateway", title(ROOMS[1].0));
    let said = until(&mut mortal, "enter gate", &[refused, &crypt]);
    problems.extend(lacks(refused, &said));
    if said.contains(&crypt) {
        shown(&mut mortal, WAYS[3]);
    }

    // One of the two in the hall is called, whoever comes.
    shown(&mut mortal, "up");
    let is_kept_out = (0..20).any(|_| {
        for monster in [GIANT, IMP] {
            shown(&mut god, &format!("at {HALL} load mob {monster}"));
        }
        let there = summons(&mut mortal, MORTAL, "propimp", &mut god);
        if let Some(there) = &there
            && there.contains("A propgiant is here.")
        {
            problems.push(format!("a giant in the house: {there}"));
        }
        for room in [HALL, HOUSE] {
            for monster in ["propgiant", "propimp"] {
                shown(&mut god, &format!("at {room} purge {monster}"));
            }
        }
        there.is_none()
    });
    if !is_kept_out {
        problems.push("nobody was too big for the house".to_owned());
    }

    let mut treant = enter(&server, TREANT);
    let polymorph = "cast 'polymorph self' ogre";
    until(&mut treant, polymorph, &["You polymorph into"]);
    shown(&mut treant, "up");
    let look = shown(&mut treant, "look");
    problems.extend(lacks(HERE, &look));
    shown(&mut treant, "quaff potion");
    let look = shown(&mut treant, "look");
    problems.extend(lacks(HOUSE_TITLE, &look));
    drop([mortal, brother, god, treant]);
    server.stop();
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("kept_out::whoever_is_brought_may_be_there");
    world.delete();
}

/// A trap can send somebody to any room of the world, and draws its number. Of the numbers up to the
/// last room most are no room, and the server read the flags of these, too. No shipped item is such a
/// trap.
#[test]
fn a_trap_sends_nobody_to_a_room_that_is_not_there() {
    let world = hall("trap");
    let mut trap = magic("trap", 14, [2, -2, 100, 50], -1);
    trap.wear_flags = 1; // ITEM_TAKE
    traveller(&world, MORTAL, |save| save.objects.push(trap));
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut mortal = enter(&server, MORTAL);
    shown(&mut mortal, "drop trap");
    // Nobody is in the tunnel, so there is room for one.
    let tunnel = title(ROOMS[3].0);
    let open = [HERE, HOUSE_TITLE, &tunnel];
    let gets = |client: &mut Client| {
        client.send("get trap");
        client.wait_for(&["feel strange", open[0], open[1], open[2]], SOON)
    };
    // They save themselves now and then.
    let sent = (0..20).find_map(|_| {
        gets(&mut mortal)
            .is_none_or(|(which, _)| which > 0)
            .then_some(())
    });
    let ended = server.wait(Duration::from_secs(1));
    let look = ended.is_none().then(|| shown(&mut mortal, "look"));
    drop(server);
    let reports = new_reports(&world);
    assert!(reports.is_empty(), "{reports:#?}");
    assert!(ended.is_none(), "{ended:?}");
    assert!(sent.is_some(), "the trap sends nobody away");
    let look = look.expect("the server goes on");
    assert!(open.iter().any(|title| look.contains(title)), "{look}");
    world.delete();
}

/// No magic leads into any room of the world any more: `NO_TRAVEL_IN`.
fn close_to_magic(world: &World) {
    let path = world.lib().join("tinyworld.wld");
    let file = fs::read(&path).unwrap();
    let mut closed = Vec::with_capacity(file.len());
    // The flags of a room stand in the first line of numbers behind its texts, after its zone.
    let (mut is_open, mut ends_a_text) = (false, false);
    let mut rooms = [0; 2];
    for line in file.split_inclusive(|byte| *byte == b'\n') {
        let text = String::from_utf8_lossy(line);
        let words: Vec<&str> = text.split_whitespace().collect();
        let numbers: Vec<i64> = words.iter().map_while(|word| word.parse().ok()).collect();
        if words.len() == 1 && text.starts_with('#') && text[1..].trim_end().parse::<i32>().is_ok()
        {
            is_open = true;
            rooms[0] += 1;
        }
        if is_open && ends_a_text && numbers.len() >= 3 {
            is_open = false;
            rooms[1] += 1;
            let flags = (numbers[1] | 1 << 9).to_string();
            let line = [&[words[0], &flags], &words[2..]].concat().join(" ");
            closed.extend(line.bytes().chain(*b"\n"));
        } else {
            closed.extend(line);
        }
        ends_a_text = line.ends_with(b"~\n");
    }
    assert!(rooms[0] == rooms[1] && rooms[0] > 11_000, "{rooms:?}");
    fs::write(path, closed).unwrap();
}
