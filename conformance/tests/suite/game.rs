//! Rare things in the game that ended the server or went wrong. The command sweep does not
//! reach them: they need a certain race, or a certain monster and item.

use std::fs;
use std::time::Duration;

use crate::sweep::{QUIET_ROOM, quiet_world};
use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, named};
use conformance::save::Save;
use conformance::server::{Client, QUICK, Server, World};
use ephyra::Source;

const GOD: &str = "propgod";
const MORTAL: &str = "propmortal";
const HUMAN: i16 = 0;
const ELF: i16 = 1;
const DRAGON: i16 = 24;

/// Someone in a room that nobody leaves or enters.
fn person(world: &World, name: &str, change: impl FnOnce(&mut Save)) {
    let mut save = named(character(&mut Source::new(7, 30)), name);
    save.home = QUIET_ROOM;
    save.objects.clear();
    save.affects.clear();
    change(&mut save);
    fs::write(world.save_path(name), save.encode()).unwrap();
}

fn god(world: &World) {
    person(world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1]; // position, and every command group
    });
}

fn enter(server: &Server, name: &str) -> Client {
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client
}

fn race(world: &World, name: &str) -> i16 {
    let bytes = fs::read(world.save_path(name)).unwrap();
    Save::decode(&bytes).unwrap().race
}

/// What a command shows. `save` comes after it, so its answer marks the end.
fn shown(client: &mut Client, command: &str) -> String {
    client.send(command);
    client.send("save");
    client.expect("Saving.")
}

/// All that `stat` says about someone, over two pages.
fn stat(god: &mut Client, name: &str) -> String {
    god.send(format!("stat {name}"));
    let first = god.expect("Press return to continue");
    first + &shown(god, "")
}

fn line_with(text: &str, part: &str) -> String {
    let line = text.lines().find(|l| l.contains(part));
    line.unwrap_or_else(|| panic!("no {part:?} in:\n{text}"))
        .to_owned()
}

/// A mortal can have a race that is not for players, from a damaged save. Its limits are
/// those of a human, and the race stays what it is.
#[test]
fn a_race_that_is_not_for_players_has_human_limits() {
    let world = quiet_world("dragon");
    god(&world);
    for (name, race) in [("prophuman", HUMAN), ("propdragon", DRAGON)] {
        person(&world, name, |save| {
            save.race = race;
            // Above every limit, except for the hundredths of an 18 in strength.
            save.abilities = [25, 0, 25, 25, 25, 25, 25];
        });
    }
    let server = world.start();
    let mut god = enter(&server, GOD);
    let [human, dragon] = ["prophuman", "propdragon"].map(|name| {
        let mut client = enter(&server, name);
        let score = shown(&mut client, "score");
        let stat = stat(&mut god, name);
        client.leave();
        [
            line_with(&score, "dexterity bonus"),
            line_with(&score, "points of damage"),
            line_with(&stat, "Str:["),
        ]
    });
    assert_eq!(human, dragon);
    server.stop();
    assert_eq!(race(&world, "propdragon"), DRAGON);
    world.delete();
}

#[test]
fn a_god_can_only_set_a_race_that_the_character_can_have() {
    let world = quiet_world("setrace");
    god(&world);
    person(&world, MORTAL, |save| save.race = HUMAN);
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    for (number, answer) in [
        ("99", "There is no race with that number."),
        ("24", "A mortal can only have a player race."),
    ] {
        let said = shown(&mut god, &format!("@set race {MORTAL} {number}"));
        assert!(said.contains(answer), "{number}: {said}");
        shown(&mut mortal, "score");
        assert_eq!(race(&world, MORTAL), HUMAN, "{number}");
    }
    shown(&mut god, &format!("@set race {MORTAL} {ELF}"));
    shown(&mut mortal, "score");
    assert_eq!(race(&world, MORTAL), ELF);
    server.stop();
    world.delete();
}

/// The mortal gives the orc lattimore a new `item`, called `word`. Lattimore remembers who
/// gave him what, but has no memory before his first move, soon after he is made. Then he
/// may also leave, so another one is made until one takes the gift.
fn give_lattimore(god: &mut Client, mortal: &mut Client, item: i32, word: &str) {
    shown(god, &format!("load obj {item}"));
    shown(god, &format!("give {word} {MORTAL}"));
    for _ in 0..5 {
        god.send("load mob 21141");
        mortal.expect("has summoned an orc");
        mortal.send(format!("give {word} orc"));
        let answers = ["to an orc.", "No one by that name"];
        match mortal.wait_for(&answers, Duration::from_secs(10)) {
            Some((0, _)) => return,
            Some(_) => {}
            None => panic!("no answer; the connection is closed: {}", mortal.closed),
        }
    }
    panic!("every orc left before it got the {word}");
}

#[test]
fn a_gift_to_lattimore_changes_him_and_not_the_giver() {
    let world = quiet_world("lattimore");
    god(&world);
    person(&world, MORTAL, |save| save.title = b"the Giver".to_vec());
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);

    // A key that he does not want, when he remembers no one.
    give_lattimore(&mut god, &mut mortal, 62, "key");
    shown(&mut mortal, "score");

    // Rotten food, which he runs from. He may have left when the god looks.
    let mut runs = false;
    for _ in 0..5 {
        give_lattimore(&mut god, &mut mortal, 5228, "arm");
        let room = shown(&mut god, "look");
        assert!(
            room.contains("Propmortal the Giver is standing here."),
            "{room}"
        );
        runs = room.contains("An orc is traveling down the corridor at high speed.");
        if runs {
            break;
        }
    }
    assert!(runs, "no orc ran");
    let pointer = line_with(&stat(&mut god, MORTAL), "Action pointer: ");
    assert!(pointer.ends_with("Action pointer: 0"), "{pointer}");
    server.stop();
    world.delete();
}

/// `create` takes the first and last number of the rooms to make.
#[test]
#[ignore = "do_create and CreateOneRoom in src/act.wizard.c: no limit, and a read past the zone table"]
fn a_god_cannot_create_rooms_past_the_world() {
    let world = quiet_world("create");
    god(&world);
    let mut server = world.launch(Build::Sanitize, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    // Above the last zone.
    shown(&mut god, "create 1999999999 1999999999");
    let mut problems = world.sanitizer_reports();
    problems.retain(|report| report.contains("AddressSanitizer"));
    // Rooms by the billion. Not for long: they fill the memory.
    god.send("create 1 2000000000");
    god.send("save");
    if god.wait_for(&["Saving."], Duration::from_secs(2)).is_none() {
        problems.push("it is still creating rooms".into());
    }
    drop(server);
    assert!(problems.is_empty(), "{problems:?}");
    world.delete();
}
