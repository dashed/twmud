//! Saves that go through the real server: written by the independent encoder, loaded,
//! played for a moment and saved again. The file must come back the same, apart from the
//! fields in [`UPDATED`].

use std::fs;
use std::time::{Duration, Instant};

use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, name, named, now};
use conformance::save::{Affect, Field, Role, Save};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;

/// What a login and a save change, and why. Everything else must survive.
const UPDATED: [(&str, &str); 3] = [
    ("logon", "the time of the save (write_player)"),
    (
        "played",
        "grows by the time since the last save (write_player)",
    ),
    (
        "armor",
        "set from dexterity at each login, so the stored value is never used (reset_char)",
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

pub fn load(world: &World, name: &str) -> Save {
    let bytes = fs::read(world.save_path(name)).unwrap();
    assert_eq!(tw::saves::check(&bytes), Ok(()), "{name}: tw check-saves");
    Save::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Log every character in and out again, all at the same time.
pub fn visit(server: &Server, count: usize) {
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

pub fn check_updated(before: &Save, after: &Save, who: &str) {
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

/// What each pulse of the server takes, in microseconds: as long as in the game.
const PULSE: u32 = 250_000;
/// After so many pulses an hour of the game begins: everybody gets hungry, and heals.
const HOUR: u32 = 300;

/// On a machine that has too much to do an hour can begin while they play. It is no fault of a save
/// then that they have changed, and they come once more.
fn round_trip(seed: u64) {
    for _ in 0..3 {
        let start = Instant::now();
        let saves = two_visits(seed);
        // No pulse is shorter, so there was none in which an hour began.
        if start.elapsed() < Duration::from_micros(u64::from(PULSE * HOUR)) {
            return are_unchanged(seed, saves);
        }
    }
    panic!("three times an hour of the game went by before twenty logins were over");
}

/// Everybody as they were before, after the first login and after the second one.
fn two_visits(seed: u64) -> [Vec<Save>; 3] {
    let world = World::new("roundtrip");
    let before: Vec<Save> = (0..CHARACTERS)
        .map(|i| {
            let mut save = named(character(&mut Source::new(seed + i as u64, 30)), &name(i));
            if i == 0 {
                // The original server wrote a stray byte after the 20 tongues. It is skipped.
                *save.talks.last_mut().unwrap() = 77;
            }
            fs::write(world.save_path(&name(i)), save.encode()).unwrap();
            *save.talks.last_mut().unwrap() = 0;
            save
        })
        .collect();
    let server = world.start_at(PULSE);
    visit(&server, CHARACTERS);
    let once: Vec<Save> = (0..CHARACTERS).map(|i| load(&world, &name(i))).collect();
    visit(&server, CHARACTERS);
    let twice: Vec<Save> = (0..CHARACTERS).map(|i| load(&world, &name(i))).collect();
    server.stop();
    world.delete();
    [before, once, twice]
}

fn are_unchanged(seed: u64, [before, once, twice]: [Vec<Save>; 3]) {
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
#[test]
fn damaged_saves_do_not_stop_the_server() {
    let damage: [(&str, &[u8]); 4] = [
        ("magic", &[0; 4]),
        ("tongue count", &5000i32.to_le_bytes()),
        ("tongue count", &(-1i32).to_le_bytes()),
        ("skill count", &3000i16.to_le_bytes()),
    ];
    let world = World::new("damaged");
    for (i, (field, value)) in damage.iter().enumerate() {
        let save = named(character(&mut Source::new(1, 30)), &name(i));
        let (mut bytes, fields) = save.encode_with_fields();
        let Field { start, len, .. } = *fields
            .iter()
            .find(|f| f.name == *field && f.role != Role::Value)
            .unwrap();
        assert_eq!(len, value.len());
        bytes[start..start + len].copy_from_slice(value);
        // Enough bytes for the server to believe the count.
        bytes.extend([0; 8000]);
        fs::write(world.save_path(&name(i)), bytes).unwrap();
    }
    // This one reads well, but no race has its number.
    let last = name(damage.len());
    let mut save = named(character(&mut Source::new(1, 30)), &last);
    save.race = 99;
    fs::write(world.save_path(&last), save.encode()).unwrap();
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

/// An effect on strength is applied one point at a time, as many as the save says. Without a
/// limit, each of these takes the server about two seconds.
#[test]
fn huge_strength_effects_do_not_stall_the_start() {
    let world = World::new("strength");
    let mut save = named(character(&mut Source::new(1, 30)), &name(0));
    let huge = Affect {
        kind: 1,
        duration: 100,
        modifier: i32::MAX,
        location: 1, // APPLY_STR
        bitvector: 0,
    };
    save.affects = vec![huge; 10];
    fs::write(world.save_path(&name(0)), save.encode()).unwrap();
    // Not part of the start.
    compile::server(Build::Normal);
    let start = Instant::now();
    let server = world.start();
    let took = start.elapsed();
    server.stop();
    world.delete();
    // Usually 0.2 s, but other tests may be building a server at the same time.
    assert!(took < Duration::from_secs(5), "it took {took:?}");
}

/// Type the name and password of every one of these saves at one server, all at the same
/// time. Returns what ended the server, if anything did.
fn ended_by(saves: &[Vec<u8>]) -> Option<String> {
    let world = World::new("truncated");
    for (i, bytes) in saves.iter().enumerate() {
        fs::write(world.save_path(&name(i)), bytes).unwrap();
    }
    let mut server = world.start();
    std::thread::scope(|scope| {
        for i in 0..saves.len() {
            let server = &server;
            scope.spawn(move || {
                let Some(mut client) = server.try_connect() else {
                    return;
                };
                for line in [&name(i), PASSWORD, "", "1", "score"] {
                    client.send(line);
                    client.wait_for(&["\0never"], Duration::from_millis(700));
                }
            });
        }
    });
    if let Some(status) = server.ended() {
        return Some(format!("{status}\n{}", tail(&world.log(), 5)));
    }
    server.stop();
    world.delete();
    None
}

/// `lib/` in the repository has two characters whose files were cut short long ago. Wherever
/// the cut is, typing the name and password must not stop the server for everyone.
#[test]
fn logging_in_to_a_truncated_save_does_not_stop_the_server() {
    let whole = |i| named(character(&mut Source::new(1, 30)), &name(i)).encode();
    let cut = |i: usize, tenth: usize| {
        let bytes = whole(i);
        bytes[..bytes.len() * tenth / 11].to_vec()
    };
    let all: Vec<Vec<u8>> = (0..10).map(|i| cut(i, i + 1)).collect();
    if let Some(end) = ended_by(&all) {
        // Which one was it?
        let culprits: Vec<usize> = (1..=10)
            .filter(|&tenth| ended_by(&[cut(0, tenth)]).is_some())
            .collect();
        panic!("cut to these elevenths, a save ends the server: {culprits:?}\n{end}");
    }
}

/// AddressSanitizer fills new memory with a pattern, which turns "usually zero" into "never
/// zero". Without it, the same mistake stops only some starts.
#[test]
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
