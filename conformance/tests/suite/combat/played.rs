//! What ended the server for people who fight, as they type it. The sanitizers report each use
//! of memory that is not the server's own any more, also one that happens to go well.

use std::time::Duration;

use conformance::combat::number::{ITEM_TAKE, ITEM_THROW, ITEM_WEAPON};
use conformance::compile::Build;
use conformance::playable::item;
use conformance::save::{Object, Save};
use conformance::server::{Client, QUICK, Server, World, tail};

use crate::game::{GOD, enter, god, new_reports, person, shown};
use crate::sweep::{ARENA, DUMMY, QUIET_ROOM, edit, quiet_world, toughen};

/// A server with the sanitizers is slow, and a round takes 12 pulses.
const PATIENCE: Duration = Duration::from_secs(60);
const SKILL_THROW: usize = 135;

fn start(world: &World) -> Server<'_> {
    let mut server = world.launch(Build::Sanitize, |command| World::hurry(command, QUICK));
    let ready = server.wait_until_ready();
    assert!(ready, "no server:\n{}", tail(&world.log(), 30));
    server
}

/// The server has worked to the end, and has touched nothing that is not its own.
fn close(world: World) {
    assert_eq!(new_reports(&world), Vec::<String>::new());
    world.delete();
}

/// Which of `texts` comes first.
fn first(client: &mut Client, texts: &[&str]) -> usize {
    match client.wait_for(texts, PATIENCE) {
        Some((which, _)) => which,
        None => panic!("none of {texts:?}:\n{}", tail(&client.transcript(), 25)),
    }
}

/// Someone of level 40 with 3000 hit points, who does not flee.
fn fighter(save: &mut Save) {
    save.level[2] = 40;
    save.max_level = save.level;
    (save.points.hit, save.points.max_hit) = (3_000, 3_000);
    save.abilities = [18, 0, 18, 18, 18, 18, 18];
    save.wimpy = 0;
}

/// Someone who throws well, with nine things that are thrown and have these values.
fn thrower(save: &mut Save, value: [i32; 4]) {
    fighter(save);
    // A thief can learn it, from level 9 on.
    save.class = 1 << 3;
    save.level.swap(2, 3);
    save.max_level = save.level;
    let known = save.skills.len().max(SKILL_THROW + 1);
    save.skills.resize(known, (0, 0));
    save.skills[SKILL_THROW] = (90, 0);
    let weapon = |number| Object {
        type_flag: ITEM_WEAPON as u8,
        wear_flags: (ITEM_TAKE | ITEM_THROW) as i32,
        value,
        ..item(number, -1)
    };
    save.objects = (101..=109).map(weapon).collect();
}

/// The arena is south of the quiet room, and it is light in both.
fn join(world: &World) {
    for (room, exit) in [
        (QUIET_ROOM, format!("D2\n~\n~\n0 -1 {ARENA}\n")),
        (ARENA, format!("D0\n~\n~\n0 -1 {QUIET_ROOM}\n")),
    ] {
        edit(world, "tinyworld.wld", room, |text| {
            let lit = text.replacen("\n134 0 2\n", "\n134 0 0\n", 1);
            assert_ne!(lit, text);
            lit.replacen("\nS\n", &format!("\n{exit}S\n"), 1)
        });
    }
}

// ---- Patch 0122 ----------------------------------------------------------------------------

const ARCHERS: [&str; 3] = ["propcarchera", "propcarcherb", "propcarcherc"];

/// The monster in the next room is hit or missed, and comes. Whether it did, or the weapon only
/// fell to the ground: one throw in ten does, as no skill counts for more than 90.
fn throws(archer: &mut Client) -> bool {
    first(archer, &["You throw", "clumsily drop it"]) == 0
}

/// The monster leaves the game, wherever it is, and there is a new one in the arena.
fn another(god: &mut Client) {
    for room in [ARENA, QUIET_ROOM, ARENA] {
        shown(god, &format!("goto {room}"));
        shown(god, "purge dummy");
    }
    shown(god, &format!("load mob {DUMMY}"));
}

#[test]
fn a_monster_comes_for_those_who_throw_at_it() {
    let world = quiet_world("charging");
    edit(&world, "tinyworld.mob", DUMMY, toughen);
    join(&world);
    god(&world);
    for name in ARCHERS {
        person(&world, name, |save| {
            thrower(save, [0, 1, 4, 12]);
        });
    }
    let server = start(&world);
    let mut god = enter(&server, GOD);
    another(&mut god);
    let mut archers = ARCHERS.map(|name| enter(&server, name));

    // It is gone before the round in which it would come, unless the round is too quick.
    for _ in 0..3 {
        let archer = &mut archers[0];
        loop {
            archer.send("throw thing dummy south");
            if throws(archer) {
                break;
            }
        }
        first(&mut god, &["roars angrily and charges!"]);
        another(&mut god);
    }

    // Several throw before the round, and it comes for one of them.
    loop {
        for archer in &mut archers {
            archer.send("throw thing dummy south");
        }
        let thrown = archers
            .iter_mut()
            .map(throws)
            .filter(|threw| *threw)
            .count();
        if thrown > 0 {
            for archer in &mut archers {
                first(archer, &[", and attacks!"]);
            }
        }
        if thrown > 1 {
            break;
        }
        another(&mut god);
    }
    drop(archers);
    drop(god);
    server.stop();
    close(world);
}
