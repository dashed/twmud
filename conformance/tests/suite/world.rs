//! What the server has in its memory after it read the files of the world: `drive/world.c` calls
//! what the server calls at a start, and prints it.

use std::fs;
use std::process::{Command, Output};

use conformance::compile::{self, Build};
use conformance::scratch;

/// A world of two rooms, two kinds of monsters and one kind of item, with these zones, and with
/// a change.
fn load(zones: &str, change: (&str, &str)) -> Output {
    let monster = |number| {
        format!(
            "#{number}\nwolf~\na wolf~\nA wolf.\n~\nGrey.\n~\n0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
        )
    };
    let monsters = format!("{}{}$~\n", monster(3), monster(4));
    let files = [
        ("tinyworld.zon", zones),
        (
            "tinyworld.wld",
            "#1\nA~\n~\n0 0 0\nS\n#2\nB~\n~\n0 0 0\nS\n$~\n",
        ),
        ("tinyworld.mob", &monsters),
        (
            "tinyworld.obj",
            "#1\nsword~\na sword~\nA sword.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n$~\n",
        ),
        ("tinyworld.shp", "$~\n"),
        ("mobprogs/mobprog.ini", "3 none"),
        ("progs/mobprog.ini", ""),
        ("progs/objprog.ini", ""),
        ("progs/roomprog.ini", ""),
        ("progs/zoneprog.ini", ""),
    ];
    let top = scratch("world");
    for (name, text) in files {
        let path = top.join("lib").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text.replace(change.0, change.1)).unwrap();
    }
    let output = Command::new(compile::driver("world", Build::Sanitize))
        .arg("1") // and makes one of each kind of monster
        .current_dir(top.join("lib"))
        .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
        .output()
        .unwrap();
    fs::remove_dir_all(top).unwrap();
    output
}

/// A room that no zone has, in a world with as many zones as the table of the server has room for.
/// The server looks through the zones, and not behind the table (patch 0084).
#[test]
fn a_room_behind_the_last_zone_is_refused() {
    let zones = (0..100).map(|i| format!("#{i}\nZone {i}~\n{} 30 2\nS\n", i + 9));
    let zones = zones.collect::<String>() + "$~\n";
    let output = load(&zones, ("#2\n", "#109\n"));
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(!log.contains("AddressSanitizer"), "{log}");
    assert!(log.contains("Room 109 is outside of any zone."), "{log}");
    assert!(output.status.success(), "{log}");
}

/// A `~` ends a text of a monster also when space stands behind it (patch 0086).
#[test]
fn space_may_stand_behind_the_end_of_a_text() {
    let output = load(
        "#1\nTown~\n9 30 2\nS\n$~\n",
        ("#4\nwolf~\na wolf~\n", "#4\nwolf~\na wolf~ \n"),
    );
    let world = String::from_utf8_lossy(&output.stdout);
    let field = |monster, name| {
        let field = format!("first_mob\t{monster}\t{name}\t");
        world.lines().find_map(|line| line.strip_prefix(&field))
    };
    for monster in [3, 4] {
        assert_eq!(field(monster, "player.short_descr"), Some("a wolf"));
        assert_eq!(
            field(monster, "player.long_descr"),
            Some("A wolf.\\x0a\\x0d")
        );
        assert_eq!(field(monster, "unreadable"), None);
    }
}
