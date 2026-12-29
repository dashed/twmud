//! Nobody is lost, doubled or written over by a new name or by a death, whatever the disk does.

use std::fs;
use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::playable::{PASSWORD, item, named, plain_character};
use conformance::save::{Object, Save};
use conformance::server::{Client, QUICK, Server, World};
use conformance::{insert, interposer};

use crate::game::{GOD, enter, god, new_reports, person, shown};
use crate::gone::mount;
use crate::save_trace::next_second;
use crate::sweep::{ARENA, QUIET_ROOM, edit, quiet_world};

const OLD: &str = "propkeep";
/// The recorder watches every file with [`OLD`] in its name, so these too.
const NEW: &str = "propkeeper";
const OTHER: &str = "propother";
const GOLD: i32 = 1_234;
const PATIENCE: Duration = Duration::from_secs(20);

fn load(world: &World, name: &str) -> Option<Save> {
    let file = fs::read(world.save_path(name)).ok()?;
    Some(Save::decode(&file).unwrap_or_else(|_| panic!("the save of {name} is damaged")))
}

/// The short descriptions of all that they have, in order, and their gold with that in the bank,
/// where it goes with a death.
fn owns(save: &Save) -> (Vec<String>, i32) {
    let name = |object: &Object| String::from_utf8(object.short.clone()).unwrap();
    let mut things: Vec<String> = save.objects.iter().map(name).collect();
    things.sort();
    (things, save.points.gold + save.points.bank)
}

fn things() -> (Vec<String>, i32) {
    ((1..=5).map(|n| format!("thing {n}")).collect(), GOLD)
}

fn with_things(save: &mut Save) {
    save.objects = (1..=5).map(|n| item(n, -1)).collect();
    (save.points.gold, save.points.bank) = (GOLD, 0);
    save.wimpy = 0;
    // Whoever has drunk goes anywhere.
    save.conditions = [0, 24, 24];
    // The corpse of a player up to level 90 goes to the temple, and this one stays where they die.
    (save.level, save.max_level) = ([95; 16], [95; 16]);
}

fn world(label: &str) -> World {
    let world = quiet_world(label);
    fs::create_dir_all(world.lib().join("mail/p")).unwrap();
    god(&world);
    person(&world, OLD, with_things);
    world
}

fn launch(world: &World, build: Build) -> Server<'_> {
    let mut server = world.launch(build, |command| World::hurry(command, QUICK / 4));
    assert!(server.wait_until_ready(), "{}", world.log());
    server
}

/// What the god reads after giving `old` a new name.
fn rename(god: &mut Client, old: &str, new: &str) -> String {
    shown(god, &format!("string char {old} name {new}"))
}

fn file(world: &World, folder: &str, name: &str) -> PathBuf {
    world.lib().join(folder).join(&name[..1]).join(name)
}

/// Their things, letters, corpse and place among the heroes go with them, and nobody is left under
/// the old name.
#[test]
fn a_new_name_takes_all_along() {
    let world = world("rename");
    let mail = "mail/p";
    let letters = |name: &str| world.lib().join(mail).join(format!("{name}.mail"));
    let mut server = launch(&world, Build::Sanitize);
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, OLD);
    // They die, and come back for a part of what they had.
    god.send(format!("kill {OLD}"));
    player.expect("Pick one: ");
    player.enter_game();
    shown(&mut god, &format!("goto {OLD}"));
    fs::write(letters(OLD), "a letter").unwrap();
    assert!(shown(&mut god, "herolist").contains("Propkeep "));

    let said = rename(&mut god, OLD, NEW);
    assert!(
        said.contains("You have changed the name of a player."),
        "{said}"
    );
    // They are saved under it.
    player.expect("Saving.");
    let said = shown(&mut player, "name");
    assert!(said.contains("Name: Propkeeper"), "{said}");
    let heroes = shown(&mut god, "herolist");
    assert!(
        heroes.contains("Propkeeper ") && !heroes.contains("Propkeep "),
        "{heroes}"
    );
    assert_eq!(fs::read(letters(NEW)).unwrap(), b"a letter");
    assert!(!letters(OLD).exists());
    // Whoever takes something out of the corpse of another player is in the log.
    let got = shown(&mut player, "get all corpse");
    assert!(!world.log().contains("LOOT"), "{}", world.log());

    assert_eq!(load(&world, OLD), None);
    player.leave();
    let save = load(&world, NEW).expect("their save");
    assert_eq!(save.name, b"Propkeeper");
    assert_eq!(owns(&save), things(), "{got}");

    // The old name is free, and whoever takes it is somebody else.
    let mut another = server.connect();
    another.create(OLD, PASSWORD);
    another.enter_game();
    another.leave();
    let (their, gold) = owns(&load(&world, OLD).unwrap());
    assert!(
        gold != GOLD && !their.iter().any(|one| one.starts_with("thing ")),
        "{gold} {their:?}"
    );
    let mut player = enter(&server, NEW);
    player.leave();
    assert_eq!(owns(&load(&world, NEW).unwrap()), things());
    assert_eq!(server.ended(), None, "{}", world.log());
    assert_eq!(new_reports(&world), Vec::<String>::new());
    god.leave();
    server.stop();
    world.delete();
}

/// A name that somebody has is refused, whoever they are, and changes nothing.
#[test]
fn nobody_gets_the_name_of_another() {
    let world = world("taken");
    person(&world, OTHER, |_| {});
    let mut server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let player = enter(&server, OLD);
    let taken = |said: &str| said.contains("There is already a player by that name.");
    let before = fs::read(world.save_path(OTHER)).unwrap();

    // Somebody who is not there, and who is written in other letters.
    for name in [OTHER, "PropOther"] {
        let said = rename(&mut god, OLD, name);
        assert!(taken(&said), "{name}: {said}");
    }
    assert!(fs::read(world.save_path(OTHER)).unwrap() == before);

    // Somebody who has no save yet.
    let mut maker = server.connect();
    maker.send("Propmaker");
    maker.expect("(Y/N)? ");
    let said = rename(&mut god, OLD, "propmaker");
    assert!(taken(&said), "{said}");

    // A folder that lets no new name in.
    let folder = file(&world, "players.d", "x").parent().unwrap().to_owned();
    fs::remove_dir_all(&folder).unwrap();
    let said = rename(&mut god, OLD, "xantippe");
    assert!(said.contains("so they keep their name"), "{said}");

    assert_eq!(owns(&load(&world, OLD).unwrap()), things());
    // Another capital letter is no other name.
    let said = rename(&mut god, OLD, "PropKeep");
    assert!(
        said.contains("You have changed the name of a player."),
        "{said}"
    );
    assert_eq!(load(&world, OLD).unwrap().name, b"PropKeep");
    assert_eq!(server.ended(), None);
    drop((player, maker));
    server.stop();
    world.delete();
}

/// Nobody is there to be told of the new name.
#[test]
fn whoever_has_no_link_keeps_their_save() {
    let world = world("nolink");
    let mut server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let player = enter(&server, OLD);
    drop(player);
    god.expect("has lost");
    let said = rename(&mut god, OLD, NEW);
    assert!(
        said.contains("You have changed the name of a player."),
        "{said}"
    );
    assert_eq!(load(&world, OLD), None);
    let mut player = server.connect();
    player.send(NEW);
    player.expect("Password: ");
    player.send(PASSWORD);
    player.expect("Reconnecting.");
    player.leave();
    assert_eq!(owns(&load(&world, NEW).unwrap()), things());
    assert_eq!(server.ended(), None);
    server.stop();
    world.delete();
}

/// A god is in the body of a monster, and their own is not saved then.
#[test]
fn whoever_is_in_another_shape_keeps_their_save() {
    let world = world("shape");
    person(&world, OTHER, |save| {
        with_things(save);
        save.trust = 8;
        save.god_info = [1, -1];
    });
    let mut server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let mut other = enter(&server, OTHER);
    other.send("switch patroclus");
    other.expect("Ok.");
    let said = rename(&mut god, OTHER, "propshape");
    assert!(
        said.contains("You have changed the name of a player."),
        "{said}"
    );
    assert_eq!(load(&world, OTHER), None);
    assert!(!file(&world, "gods.d", OTHER).exists());
    let save = load(&world, "propshape").expect("their save");
    assert_eq!(owns(&save).0, things().0);
    other.send("return");
    other.expect("You return to your original form.");
    other.leave();
    let save = load(&world, "propshape").unwrap();
    assert_eq!(
        (&save.name[..], owns(&save).0),
        (&b"Propshape"[..], things().0)
    );
    assert_eq!(server.ended(), None);
    server.stop();
    world.delete();
}

/// The server is killed before each file operation of a new name in turn. There is always one of
/// them, who has everything, and after the next login their save has the right name.
#[test]
fn a_kill_while_a_name_changes_loses_nobody() {
    let mut names = Vec::new();
    // How many operations the login takes, which saves too. The first server is not killed.
    let mut login = 0;
    for kill in 0.. {
        let world = world("renamekill");
        let log = world.root.join("operations");
        let before = load(&world, OLD).unwrap();
        let mut server = world.launch(Build::Normal, |command| {
            World::hurry(command, QUICK / 4);
            insert(command, &interposer("fileops"));
            command.env("FILEOPS_WATCH", format!("p/{OLD}"));
            command.env("FILEOPS_LOG", &log);
            if kill > 0 {
                command.env("FILEOPS_KILL", (login + kill).to_string());
            }
        });
        assert!(server.wait_until_ready(), "{}", world.log());
        let mut god = enter(&server, GOD);
        let mut player = server.connect();
        player.log_in(OLD, PASSWORD);
        player.send("1");
        player.expect("watch your back!");
        let operations = fs::read_to_string(&log).unwrap().lines().count();
        god.send(format!("string char {OLD} name {NEW}"));
        if god
            .wait_for(&["You have changed the name"], PATIENCE)
            .is_some()
        {
            // Another save would come when it stops.
            server.signal(libc::SIGKILL);
            drop((god, player, server));
            world.delete();
            if kill > 0 {
                break;
            }
            login = operations;
            continue;
        }
        let status = server.wait(PATIENCE).expect("killed");
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        let there = [OLD, NEW].map(|name| load(&world, name));
        let (name, save) = match there {
            [Some(save), None] => (OLD, save),
            [None, Some(save)] => (NEW, save),
            [old, new] => panic!(
                "killed before {kill}: old {}, new {}",
                old.is_some(),
                new.is_some()
            ),
        };
        assert_eq!(owns(&save), owns(&before));

        drop((god, player, server));
        let server = launch(&world, Build::Normal);
        let mut player = enter(&server, name);
        player.leave();
        let save = load(&world, name).unwrap();
        assert!(
            save.name.eq_ignore_ascii_case(name.as_bytes()),
            "killed before {kill}"
        );
        assert_eq!(owns(&save), things());
        server.stop();
        world.delete();
        names.push(name);
    }
    // Both names came up, in this order.
    names.dedup();
    assert_eq!(names, [OLD, NEW]);
}

/// The save after a new name fails, and then the server is killed. The file has the old name in it.
/// Whose it is, its own name says.
#[test]
fn a_save_is_of_whom_the_file_is_named_after() {
    let world = world("whose");
    let server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, OLD);
    let in_the_way = world.save_path(NEW).with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();
    rename(&mut god, OLD, NEW);
    player.expect("!!!SAVE FAILED!!!");
    server.signal(libc::SIGKILL);
    drop((server, player, god));
    fs::remove_dir(&in_the_way).unwrap();
    assert!(
        load(&world, NEW)
            .unwrap()
            .name
            .eq_ignore_ascii_case(OLD.as_bytes())
    );

    // The name of a god in a file gives nobody what the god has, and takes nothing from the god.
    let gods = [world.save_path(GOD), file(&world, "gods.d", GOD)];
    let before = gods.clone().map(|path| fs::read(path).unwrap());
    let imposter = named(plain_character(OTHER), GOD);
    fs::write(world.save_path(OTHER), imposter.encode()).unwrap();

    let server = launch(&world, Build::Normal);
    let mut player = enter(&server, NEW);
    let mut other = enter(&server, OTHER);
    assert!(shown(&mut other, "name").contains("Name: Propother"));
    let said = shown(&mut other, &format!("string char {NEW} name Nobody"));
    assert!(!said.contains("changed the name"), "{said}");
    assert!(shown(&mut other, "goto 3001").contains("Wanna try typing that again?"));
    player.leave();
    other.leave();
    let save = load(&world, NEW).unwrap();
    assert_eq!(
        (&save.name[..], owns(&save)),
        (&b"Propkeeper"[..], things())
    );
    assert_eq!(load(&world, OTHER).unwrap().name, b"Propother");
    assert!(gods.map(|path| fs::read(path).unwrap()) == before);
    assert!(!file(&world, "gods.d", OTHER).exists());
    server.stop();
    world.delete();
}

/// Somebody dies while the disk refuses their save. Their things are in the corpse and their gold in
/// the bank, and nowhere else, whatever they do next.
#[test]
fn a_death_that_cannot_be_saved_doubles_nothing() {
    let world = world("deathfull");
    person(&world, OTHER, |save| {
        (save.points.gold, save.points.bank) = (0, 0)
    });
    let server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, OLD);
    let mut other = enter(&server, OTHER);
    let in_the_way = world.save_path(OLD).with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();

    god.send(format!("kill {OLD}"));
    player.expect("!!!SAVE FAILED!!! The game cannot store you. Do not leave before 'save' works.");
    // The writer first unlinks the temporary file. Ask the same filesystem
    // how it reports an attempted unlink of a directory (EISDIR or EPERM).
    let refusal = fs::remove_file(&in_the_way).unwrap_err();
    let code = refusal.raw_os_error().unwrap();
    assert!(matches!(code, libc::EISDIR | libc::EPERM));
    let reason = refusal.to_string();
    let message = reason
        .strip_suffix(&format!(" (os error {code})"))
        .unwrap_or(&reason);
    let why = format!("Can't create players.d/p/{OLD}.tmp: {message}");
    assert!(world.log().contains(&why), "{}", world.log());
    let got = shown(&mut other, "get all corpse");
    // They are in the game, with nothing, and cannot leave.
    player.send("quit");
    player.expect("!!! SAVE FAILED !!!");
    fs::remove_dir(&in_the_way).unwrap();
    let carried = shown(&mut player, "inventory");
    assert!(
        carried.contains("You are carrying:") && !carried.contains("thing "),
        "{carried}"
    );
    player.leave();
    let left = (Vec::new(), GOLD);
    assert_eq!(owns(&load(&world, OLD).unwrap()), left);

    enter(&server, OLD).leave();
    other.leave();
    assert_eq!(owns(&load(&world, OLD).unwrap()), left);
    assert_eq!(
        owns(&load(&world, OTHER).unwrap()),
        (things().0, 0),
        "{got}"
    );
    server.stop();
    world.delete();
}

/// A crash saves whoever is in the game, so also somebody who died and could not be saved. That is
/// newer than their last save, and the next start takes it: what the corpse had does not come back.
#[test]
fn a_crash_after_a_death_that_cannot_be_saved_gives_nothing_back() {
    let world = world("deathcrash");
    let mut server = launch(&world, Build::Normal);
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, OLD);
    let in_the_way = world.save_path(OLD).with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();
    next_second();

    god.send(format!("kill {OLD}"));
    player.expect("!!!SAVE FAILED!!! The game cannot store you.");
    server.crash();
    drop((god, player, server));
    fs::remove_dir(&in_the_way).unwrap();
    assert_eq!(owns(&load(&world, OLD).unwrap()), things());

    let mut start = Command::new(env!("CARGO_BIN_EXE_prepare"));
    start.args([&world.lib(), &world.root]).arg("serve");
    assert!(start.status().unwrap().success());
    assert_eq!(owns(&load(&world, OLD).unwrap()), (Vec::new(), GOLD));
    world.delete();
}

/// How somebody comes to die in a room without a way out. No mount walks into one, but a room can
/// bring both there, one after the other.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fall {
    Walks,
    /// They come first, and their mount dies in the room before.
    WithTheirMount,
    /// Their mount comes first, and they die in the room before.
    WithTheirRider,
}

/// A death trap leaves their things where they died, and kills whoever rides with whom, one from
/// within the other. If the disk refuses the save of the player, they are at home with nothing, and
/// on no mount; what they had is there once.
#[test]
fn a_death_trap_that_cannot_be_saved_doubles_nothing() {
    std::thread::scope(|scope| {
        for way in [Fall::Walks, Fall::WithTheirMount, Fall::WithTheirRider] {
            scope.spawn(move || falls(way));
        }
    });
}

fn falls(way: Fall) {
    const TRAP: i32 = 533;
    const BETWEEN: i32 = 540;
    let world = world(&format!("trap-{way:?}"));
    // North is the trap, and east a room that brings everybody there: whoever came last goes first,
    // and that is the mount. With one more in between they are the other way round.
    edit(&world, "tinyworld.wld", QUIET_ROOM, |room| {
        let ways = format!("D0\n~\n~\n0 -1 {TRAP}\nD1\n~\n~\n0 -1 {ARENA}\n");
        let end = room.rfind("S\n").unwrap();
        [&room[..end], &ways, &room[end..]].concat()
    });
    let flags = |room: &str, change: &dyn Fn(&str) -> String| {
        let is_flags = |line: &&str| line.starts_with("134 ");
        let line = room.lines().find(is_flags).expect("a line with the flags");
        let sector = line.rsplit(' ').next().unwrap();
        room.replacen(line, &change(sector), 1)
    };
    edit(&world, "tinyworld.wld", TRAP, |room| {
        let room = room.replacen("The Beach~", "The Trap~", 1);
        flags(&room, &|sector| format!("134 2 {sector}"))
    });
    let first = if way == Fall::WithTheirMount {
        BETWEEN
    } else {
        TRAP
    };
    for (from, to) in [(ARENA, first), (BETWEEN, TRAP)] {
        edit(&world, "tinyworld.wld", from, |room| {
            flags(room, &|sector| format!("134 0 -1 10 {to} 0 {sector}"))
        });
    }
    let server = launch(&world, Build::Sanitize);
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, OLD);
    if way != Fall::Walks {
        shown(&mut god, "load mob 3012");
        mount(&mut player);
    }
    let in_the_way = world.save_path(OLD).with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();

    player.send(if way == Fall::Walks { "north" } else { "east" });
    player.expect("!!!SAVE FAILED!!! The game cannot store you. Do not leave before 'save' works.");
    let theirs = if way == Fall::WithTheirRider {
        ARENA
    } else {
        TRAP
    };
    let mut deaths = vec![format!("Propkeep hit a death trap: {theirs}")];
    match way {
        Fall::Walks => {}
        Fall::WithTheirMount => deaths.push(format!("A small horse hit a death trap: {BETWEEN}")),
        Fall::WithTheirRider => deaths.push(format!("A small horse hit a death trap: {TRAP}")),
    }
    let log = world.log();
    for death in deaths {
        assert!(log.contains(&death), "{way:?}: no {death} in {log}");
    }
    shown(&mut god, "");
    let seen = shown(&mut god, "look");
    assert!(seen.contains("Propkeep"), "{way:?}: {seen}");
    assert!(!seen.contains("horse"), "{way:?}: {seen}");
    let seen = shown(&mut god, &format!("look {OLD}"));
    assert!(!seen.contains("is mounted on"), "{way:?}: {seen}");

    fs::remove_dir(&in_the_way).unwrap();
    player.leave();
    assert_eq!(owns(&load(&world, OLD).unwrap()), (Vec::new(), GOLD));
    // The room brings all that is in it to the trap, with the god.
    god.send(format!("goto {theirs}"));
    if way == Fall::WithTheirRider {
        shown(&mut god, "");
        let start = Instant::now();
        loop {
            let seen = shown(&mut god, "look");
            if seen.contains("The Trap") {
                break;
            }
            let waited = start.elapsed();
            assert!(waited < 3 * PATIENCE, "never in the trap: {seen}");
        }
    }
    let got = shown(&mut god, "get all");
    let things = got.matches("You get thing ").count();
    assert_eq!(things, 5, "{way:?}: {got}");
    assert_eq!(new_reports(&world), Vec::<String>::new(), "{way:?}");
    god.leave();
    server.stop();
    world.delete();
}
