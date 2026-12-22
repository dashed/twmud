//! Saves that go through the real server: written by the independent encoder, loaded,
//! played for a moment and saved again. The file must come back the same, apart from the
//! fields in [`UPDATED`].

use std::fs;

use crate::side_by_side;
use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, name, named, now};
use conformance::save::{Field, Role, Save};
use conformance::server::{Client, Server, World, tail};
use conformance::tw;
use ephyra::Source;

/// What a login and a save change, and why. Everything else must survive.
const UPDATED: [(&str, &str); 4] = [
    ("logon", "the time of the save (write_player)"),
    (
        "played",
        "grows by the time since the last save (write_player)",
    ),
    (
        "armor",
        "set from dexterity at each login, so the stored value is never used (reset_char)",
    ),
    // Not rightly: remove this line when `the_movement_bonus_survives_a_login` passes.
    (
        "max_move",
        "set to zero by reset_char, a bug that compat/ will fix",
    ),
];

const CHARACTERS: usize = 10;

/// `CONFORMANCE_SEED` repeats a failing run.
fn seed() -> u64 {
    match std::env::var("CONFORMANCE_SEED") {
        Ok(seed) => seed.parse().expect("CONFORMANCE_SEED is a number"),
        Err(_) => now() as u64,
    }
}

fn load(world: &World, name: &str) -> Save {
    let bytes = fs::read(world.save_path(name)).unwrap();
    assert_eq!(tw::saves::check(&bytes), Ok(()), "{name}: tw check-saves");
    Save::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Log every character in and out again, all at the same time.
fn visit(server: &Server, count: usize) {
    std::thread::scope(|scope| {
        for i in 0..count {
            scope.spawn(move || {
                let mut client = server.connect();
                client.log_in(&name(i), PASSWORD);
                client.enter_game();
                client.leave();
            });
        }
    });
}

fn check_updated(before: &Save, after: &Save, who: &str) {
    assert!(
        (before.logon..=now()).contains(&after.logon),
        "{who}: logon {}",
        after.logon
    );
    let online = after.logon - before.logon;
    assert_eq!(after.played, before.played + online, "{who}: played");
    let changed: Vec<_> = before
        .differences(after)
        .into_iter()
        .filter(|(field, ..)| {
            !UPDATED
                .iter()
                .any(|(u, _)| field.strip_suffix("#0") == Some(u))
        })
        .collect();
    assert!(changed.is_empty(), "{who}: changed {changed:?}");
}

fn round_trip(seed: u64) {
    let world = World::new("roundtrip");
    let before: Vec<Save> = (0..CHARACTERS)
        .map(|i| {
            let save = named(character(&mut Source::new(seed + i as u64, 30)), &name(i));
            fs::write(world.save_path(&name(i)), save.encode()).unwrap();
            save
        })
        .collect();
    let server = world.start();
    visit(&server, CHARACTERS);
    let once: Vec<Save> = (0..CHARACTERS).map(|i| load(&world, &name(i))).collect();
    visit(&server, CHARACTERS);
    let twice: Vec<Save> = (0..CHARACTERS).map(|i| load(&world, &name(i))).collect();
    server.stop();

    for (i, before) in before.iter().enumerate() {
        let who = format!("CONFORMANCE_SEED={seed}, character {i}");
        assert_eq!(once[i].items(), before.items(), "{who}: items");
        let without_items = |s: &Save| Save {
            objects: Vec::new(),
            ..s.clone()
        };
        check_updated(&without_items(before), &without_items(&once[i]), &who);
        // Each login turns the order of the items round, so two give the first order back.
        check_updated(before, &twice[i], &format!("{who}, second login"));
        assert_eq!(twice[i].points.armor, once[i].points.armor, "{who}: armor");
    }
    world.delete();
}

/// Twenty characters, ten each on two servers.
#[test]
fn generated_saves_come_back_unchanged() {
    let seed = seed();
    std::thread::scope(|scope| {
        for batch in 0..2 {
            scope.spawn(move || round_trip(seed + 1000 * batch));
        }
    });
}

/// A character made by the server itself, from its first save on.
#[test]
fn a_new_character_parses_exact_and_comes_back() {
    let world = World::new("new");
    let server = world.start();
    let mut client: Client = server.connect();
    client.create("propnew", PASSWORD);
    let first = load(&world, "propnew");
    assert_eq!(
        first.encode(),
        fs::read(world.save_path("propnew")).unwrap(),
        "re-encoding"
    );
    client.enter_game();
    client.leave();
    assert_eq!(load(&world, "propnew").name, b"Propnew");
    server.stop();
    world.delete();
}

/// New characters roll a small permanent bonus, which the original loses at the next login.
#[test]
#[ignore = "reset_char in src/db.player.c sets max_move to 0; the compat patch is not in yet"]
fn the_movement_bonus_survives_a_login() {
    let world = World::new("bonus");
    let mut save = named(character(&mut Source::new(1, 30)), "propbonus");
    save.points.max_move = 18;
    fs::write(world.save_path("propbonus"), save.encode()).unwrap();
    let server = world.start();
    for _ in 0..2 {
        let mut client = server.connect();
        client.log_in("propbonus", PASSWORD);
        client.enter_game();
        client.leave();
        assert_eq!(load(&world, "propbonus").points.max_move, 18);
    }
    server.stop();
    world.delete();
}

/// Items whose number the game world does not define, such as ones made in the game.
#[test]
#[ignore = "putobject in src/db.player.c writes obj_index[-1].virt, which is memory before the array"]
fn an_item_unknown_to_the_world_keeps_its_number() {
    let world = World::new("unknown");
    let mut save = named(character(&mut Source::new(1, 30)), "propunk");
    save.objects.truncate(1);
    assert!(!save.objects.is_empty());
    save.objects[0].vnum = -1;
    fs::write(world.save_path("propunk"), save.encode()).unwrap();
    let server = world.start();
    let mut client = server.connect();
    client.log_in("propunk", PASSWORD);
    client.enter_game();
    client.leave();
    server.stop();
    assert_eq!(load(&world, "propunk").objects[0].vnum, -1);
    world.delete();
}

/// The server reads every character when it starts. One damaged file must not stop it, or
/// make it read or write outside its own memory.
fn boots_with(label: &str, field: &str, value: &[u8]) {
    let world = World::new(label);
    let save = named(character(&mut Source::new(1, 30)), "propbad");
    let (mut bytes, fields) = save.encode_with_fields();
    let Field { start, len, .. } = *fields
        .iter()
        .find(|f| f.name == field && f.role != Role::Value)
        .unwrap();
    assert_eq!(len, value.len());
    bytes[start..start + len].copy_from_slice(value);
    // Enough bytes for the server to believe the count.
    bytes.extend([1; 8000]);
    fs::write(world.save_path("propbad"), bytes).unwrap();
    let mut server = world.launch(Build::Sanitize, |_| {});
    let ready = server.wait_until_ready();
    let bad: Vec<_> = world
        .sanitizer_reports()
        .into_iter()
        .filter(|r| r.contains("db.player.c") || r.contains("overflow"))
        .collect();
    assert!(
        ready,
        "the server did not start; {bad:?}\n{}",
        tail(&world.log(), 5)
    );
    assert!(bad.is_empty(), "{bad:?}");
    server.stop();
    world.delete();
}

#[test]
#[ignore = "read_player in src/db.player.c trusts the count and writes past `talks`"]
fn a_wrong_tongue_count_does_not_stop_the_server() {
    boots_with("tongues", "tongue count", &5000i32.to_le_bytes());
}

#[test]
#[ignore = "getskills in src/db.player.c trusts the count and writes past `skills`"]
fn a_wrong_skill_count_does_not_stop_the_server() {
    boots_with("skills", "skill count", &3000i16.to_le_bytes());
}

#[test]
fn a_wrong_magic_number_does_not_stop_the_server() {
    boots_with("magic", "magic", &[0; 4]);
}

/// `lib/` in the repository has two characters whose files were cut short long ago. Wherever
/// the cut is, typing the name and password must not stop the server for everyone.
#[test]
#[ignore = "LoadChar in src/recept.c sets ch to NULL after a read error and then reads TRUST(ch)"]
fn logging_in_to_a_truncated_save_does_not_stop_the_server() {
    let whole = named(character(&mut Source::new(1, 30)), "propcut").encode();
    let size = whole.len();
    let jobs: Vec<Box<dyn FnOnce() -> Option<String> + Send>> = (1..=10)
        .map(|tenth| {
            let bytes = whole[..whole.len() * tenth / 11].to_vec();
            Box::new(move || {
                let world = World::new("truncated");
                fs::write(world.save_path("propcut"), &bytes).unwrap();
                let mut server = world.start();
                let mut client = server.connect();
                let mut step = "typing the name";
                client.send("propcut");
                let mut ended = server.wait(std::time::Duration::from_secs(1));
                for (next, line) in [
                    ("the password", PASSWORD),
                    ("the menu", ""),
                    ("entering", "1"),
                    ("playing", "score"),
                ] {
                    if ended.is_none() && !client.closed {
                        step = next;
                        client.send(line);
                        ended = server.wait(std::time::Duration::from_secs(1));
                    }
                }
                match ended {
                    Some(status) => Some(format!(
                        "cut to {} of {size} bytes: {step} ended the server ({status})",
                        bytes.len()
                    )),
                    None => {
                        server.stop();
                        world.delete();
                        None
                    }
                }
            }) as Box<_>
        })
        .collect();
    let stopped: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(stopped.is_empty(), "{}", stopped.join("\n"));
}

/// AddressSanitizer fills new memory with a pattern, which turns "usually zero" into "never
/// zero". Without it, the same mistake stops only some starts.
#[test]
#[ignore = "zoneprogs2 of a zone is read before it is set: zone_table in src/db.world.c is not cleared when it grows"]
fn the_server_starts_with_dirty_memory() {
    let world = World::new("dirty");
    let mut server = world.launch(Build::Sanitize, |command| {
        command.env(
            "ASAN_OPTIONS",
            "halt_on_error=0:detect_leaks=0:max_malloc_fill_size=1000000000:malloc_fill_byte=170",
        );
    });
    let ready = server.wait_until_ready();
    assert!(ready, "{}", tail(&world.log(), 25));
    server.stop();
    world.delete();
}
