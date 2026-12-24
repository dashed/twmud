//! What the C++ server lost or broke with the saves of players: patches 0096 to 0099, and 0117.

use std::fs;

use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, item, named, plain_character};
use conformance::save::{Affect, Object, Points, Save};
use conformance::saved::Server;
use conformance::server::{Client, World};
use ephyra::Source;

use crate::game::{enter, god, person, shown};

/// A player types these lines, leaves and comes back. Returns what `alias` then says, and whether
/// the save was exact.
fn aliases_after(name: &str, lines: &[&str]) -> (String, bool) {
    let world = World::new("aliases");
    let mut save = named(character(&mut Source::new(1, 30)), name);
    save.aliases.clear();
    fs::write(world.save_path(name), save.encode()).unwrap();
    let server = world.start();
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    for line in lines {
        client.send(line);
    }
    client.leave();
    let exact = tw::saves::check(&fs::read(world.save_path(name)).unwrap()).is_ok();
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client.send("alias");
    client.expect("Your aliases:");
    let said = client.expect("/20)");
    client.leave();
    server.stop();
    world.delete();
    (said, exact)
}

/// The C++ server counted them up to the first free place, and wrote all of them.
#[test]
fn unalias_leaves_the_others() {
    let three = ["alias one look", "alias two score", "alias three who"];
    for (gone, left) in [
        ("one", ["two: score", "three: who"]),
        ("two", ["one: look", "three: who"]),
    ] {
        let unalias = format!("unalias {gone}");
        let lines: Vec<&str> = three.into_iter().chain([unalias.as_str()]).collect();
        let (said, exact) = aliases_after("propalias", &lines);
        assert!(
            left.iter().all(|alias| said.contains(alias)),
            "without {gone}: {said}"
        );
        assert!(exact, "without {gone}");
    }
}

/// What only a damaged file has: each of these ended the server, wrote into other memory, or lost
/// the item.
#[test]
fn a_damaged_save_does_no_harm() {
    let world = World::new("faults");
    let mut server = Server::start(&world, Build::Normal);
    let mut login = |change: &dyn Fn(&mut Save)| {
        let mut save = plain_character("propone");
        save.aliases = vec![(b"one".to_vec(), b"look".to_vec())];
        change(&mut save);
        fs::write(world.save_path("propone"), save.encode()).unwrap();
        let said = server.login("propone").unwrap();
        let told = |line: &String| line.starts_with("item") || line.starts_with("alias");
        said.into_iter()
            .filter(told)
            .collect::<Vec<_>>()
            .join(", ")
            .replace('\t', " ")
    };
    let of_place = |ident, owner, position| Object {
        ident,
        owner,
        ..item(1, position)
    };

    // The number that an item has in the file.
    for ident in [-5, -30_000] {
        let one = login(&|save| save.objects = vec![of_place(ident, 0, -1)]);
        assert_eq!(one, "alias one, item 0 carried", "{ident}");
    }
    let itself = login(&|save| save.objects = vec![of_place(9, 0, -1), of_place(3, 3, -1)]);
    assert_eq!(itself, "alias one, item 0 carried, item 1 carried");
    let highest = login(&|save| save.objects = vec![of_place(5, 0, -1), of_place(3, 5, -1)]);
    assert_eq!(highest, "alias one, item 0 carried, item 1 in 0");
    let gap = vec![
        of_place(1, 0, -1),
        of_place(3_000, 0, -1),
        of_place(3_001, 2_500, -1),
    ];
    let gap = login(&|save| save.objects = gap.clone());
    assert_eq!(
        gap,
        "alias one, item 0 carried, item 1 carried, item 2 carried"
    );

    // The place where it is worn.
    for position in [-9, 19, 100, 30_000] {
        let one = login(&|save| save.objects = vec![of_place(1, 0, position)]);
        assert_eq!(one, "alias one, item 0 carried", "{position}");
    }
    let twice = login(&|save| save.objects = vec![item(1, 5), item(2, 5)]);
    assert_eq!(twice, "alias one, item 0 worn 5, item 1 carried");

    // Texts that are too long, and one that is missing.
    login(&|save| save.title = vec![b'x'; 60_000]);
    login(&|save| {
        save.objects = vec![item(1, -1)];
        (save.objects[0].vnum, save.objects[0].name) = (-1, vec![b'x'; 4_000]);
    });
    let none = login(&|save| save.aliases.push((b"two".to_vec(), Vec::new())));
    assert_eq!(none, "alias one");

    // The name that others see goes into a line of the log, if an effect changes nothing known.
    let shown = login(&|save| {
        save.short_descr = vec![b'x'; 250];
        save.affects = vec![Affect {
            kind: 7,
            duration: 3,
            modifier: 1,
            location: 200,
            bitvector: 0,
        }];
    });
    assert_eq!(shown, "alias one");
    drop(server);
    world.delete();
}

/// The server closed it twice, which ended it at the start.
#[test]
fn a_file_that_is_no_save_does_not_stop_the_start() {
    let world = World::new("faults");
    fs::write(world.save_path("propbad"), b"not a save").unwrap();
    let server = world.start();
    server.stop();
    world.delete();
}

/// An item keeps its number, for when the world has it again.
#[test]
fn an_unknown_item_keeps_its_number() {
    let world = World::new("faults");
    let mut server = Server::start(&world, Build::Normal);
    let mut save = plain_character("propone");
    save.objects = vec![Object {
        vnum: 31_078,
        ..item(1, -1)
    }];
    fs::write(world.save_path("propone"), save.encode()).unwrap();
    server.login("propone").unwrap();
    server.save(3_001, 1_900_000_000).unwrap();
    let saved = Save::decode(&fs::read(world.save_path("propone")).unwrap()).unwrap();
    assert_eq!(saved.objects[0].vnum, 31_078);
    drop(server);
    world.delete();
}

/// Somebody copied the file of one character to the name of another, or the name in it is damaged.
/// The server read it, and saved over the character whose name it was.
#[test]
fn a_file_with_another_name_is_of_whom_it_is_named_after() {
    let world = World::new("saved");
    let one = named(character(&mut Source::new(1, 30)), "propone");
    let kept = one.encode();
    fs::write(world.save_path("propone"), &kept).unwrap();
    let richer = Save {
        points: Points {
            bank: 7,
            ..one.points.clone()
        },
        ..one
    };
    fs::write(world.save_path("proptwo"), richer.encode()).unwrap();
    let mut server = Server::start(&world, Build::Normal);
    let said = server.login("proptwo").unwrap();
    assert_eq!(said[0], "read");
    server.save(3_001, 1_900_000_000).unwrap();
    assert_eq!(fs::read(world.save_path("propone")).unwrap(), kept);
    let two = Save::decode(&fs::read(world.save_path("proptwo")).unwrap()).unwrap();
    assert_eq!((&two.name[..], two.points.bank), (&b"Proptwo"[..], 7));
    drop(server);
    world.delete();
}

/// What there is once in the world comes again when somebody has left with it and no save keeps it.
/// If their save has it, it does not, until they have used it up. The server kept the first for good.
///
/// `load` tells how many it believes there are: it refuses what there is enough of to a god who may
/// not load everything.
#[test]
fn what_no_save_keeps_comes_again() {
    /// `GCMD_OLOAD` in structs.h.
    const LOADS_EVERYTHING: i32 = 1 << 12;
    /// Each lies in its room after the start. No save keeps the corpse.
    const CORPSE: i32 = 30_200;
    const AT_THE_ALTAR: i32 = 30_209;
    const ROD: i32 = 21_114;
    const AT_THE_ROD: i32 = 21_141;
    let world = World::new("faults");
    god(&world);
    person(&world, "propkeeper", |save| {
        (save.trust, save.god_info) = (9, [1, !LOADS_EVERYTHING]);
        save.home = AT_THE_ALTAR;
    });
    person(&world, "propbody", |save| {
        save.objects = vec![item(1, -1)];
        (save.objects[0].vnum, save.objects[0].name) = (ROD as i16, b"rod".to_vec());
    });
    let server = world.start();
    let mut player = enter(&server, "propkeeper");
    let is_there = |player: &mut Client, kind: i32| {
        let said = shown(player, &format!("load obj {kind}"));
        said.contains("It takes REAL power")
    };
    shown(&mut player, "get corpse");
    shown(&mut player, &format!("goto {AT_THE_ROD}"));
    shown(&mut player, "get rod");
    let mut there = vec![is_there(&mut player, CORPSE), is_there(&mut player, ROD)];
    player.leave();
    player = enter(&server, "propkeeper");
    there.extend([is_there(&mut player, CORPSE), is_there(&mut player, ROD)]);
    shown(&mut player, "junk rod");
    there.push(is_there(&mut player, ROD));
    assert_eq!(there, [true, true, false, true, false]);

    // The last `load` made one. It goes, and somebody comes who has one, without their player.
    shown(&mut player, "junk rod");
    shown(&mut player, "load player propbody");
    let brought = is_there(&mut player, ROD);
    shown(&mut player, "force propbody junk rod");
    assert_eq!((brought, is_there(&mut player, ROD)), (true, false));
    player.leave();
    server.stop();
    world.delete();
}

/// A save has 16 bits for the number of an item, and the world has items up to 40001. The keys of
/// Muntham House opened nothing after a login, and so it was with every other item from there.
#[test]
fn a_key_opens_its_door_after_a_login() {
    /// The steps at whose end is a door that the key opens.
    const STEPS: i32 = 36_007;
    const KEY: i32 = 36_002;
    let world = World::new("faults");
    god(&world);
    person(&world, "propkey", |save| {
        (save.trust, save.god_info) = (9, [1, -1]);
        save.home = STEPS;
    });
    let server = world.start();
    let mut player = enter(&server, "propkey");
    shown(&mut player, &format!("load obj {KEY}"));
    for login in 0..3 {
        shown(&mut player, "lock door");
        let said = shown(&mut player, "unlock door");
        assert!(said.contains("*click*"), "after {login} logins: {said}");
        player.leave();
        player = enter(&server, "propkey");
    }
    player.leave();
    server.stop();
    world.delete();
}
