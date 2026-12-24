//! What ended the server for people who fight, as they type it. The sanitizers report each use
//! of memory that is not the server's own any more, also one that happens to go well.

use std::time::Duration;

use conformance::combat::number::{ITEM_NODROP, ITEM_TAKE, ITEM_THROW, ITEM_WEAPON, MAX_WEAR};
use conformance::compile::Build;
use conformance::playable::item;
use conformance::save::{Object, Save};
use conformance::server::{Client, QUICK, Server, World, tail};

use crate::game::{GOD, enter, god, new_reports, person, shown};
use crate::sweep::{ARENA, DUMMY, QUIET_ROOM, edit, quiet_world, toughen};

/// A server with the sanitizers is slow, and a round takes 12 pulses.
const PATIENCE: Duration = Duration::from_secs(60);
/// Where the corpses of players go (RM_MORGUE_HOLDING).
const MORGUE: i32 = 3032;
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

// ---- Patch 0123 ----------------------------------------------------------------------------

const KILLER: &str = "propckiller";
const VICTIM: &str = "propcvictim";

/// `hit` and most skills refuse to fight players, but not to throw at them. The victim wears
/// something cursed in each place, so whatever is drawn, the killer takes nothing.
#[test]
fn a_killer_leaves_what_is_cursed_in_the_corpse() {
    let world = quiet_world("loot");
    join(&world);
    god(&world);
    person(&world, KILLER, |save| thrower(save, [0, 100, 0, 0]));
    let last = MAX_WEAR as i16;
    person(&world, VICTIM, |save| {
        fighter(save);
        // Easy to hit: of no armor, and not nimble.
        save.points.armor = 100;
        save.abilities[4] = 12;
        save.home = ARENA;
        (save.points.hit, save.points.max_hit) = (1, 10);
        let mut worn: Vec<_> = (0..last).map(|place| item(place + 1, place)).collect();
        for thing in &mut worn {
            thing.extra_flags = ITEM_NODROP as i32;
            thing.value = [0; 4];
        }
        // The first that the victim carries was taken for one in the place after the last.
        worn.push(item(last + 1, -1));
        save.objects = worn;
    });
    let server = start(&world);
    let mut god = enter(&server, GOD);
    let mut victim = enter(&server, VICTIM);
    let mut killer = enter(&server, KILLER);
    loop {
        killer.send(format!("throw thing {VICTIM} south"));
        let hits = throws(&mut killer) && first(&mut killer, &["R.I.P.", "You missed"]) == 0;
        if hits {
            break;
        }
    }
    first(&mut victim, &["Pick one: "]);
    let had = shown(&mut killer, "inventory");
    let taken = (1..=last + 1).find(|number| lists(&had, *number));
    assert_eq!(taken, None, "{had}");

    shown(&mut god, &format!("goto {MORGUE}"));
    let corpse = shown(&mut god, "look in corpse");
    for number in 1..=last + 1 {
        assert!(lists(&corpse, number), "no thing {number} in {corpse}");
    }
    drop((god, victim, killer));
    server.stop();
    close(world);
}

/// Whether a list shows this thing, as `[ 1] thing 20 (excellent condition)`.
fn lists(shown: &str, number: i16) -> bool {
    let words: Vec<&str> = shown.split_whitespace().collect();
    let number = number.to_string();
    words.windows(2).any(|two| two == ["thing", &number])
}

// ---- Patch 0124 ----------------------------------------------------------------------------

const COLLECTOR: &str = "propccollector";
/// A bloody head.
const HEAD: i32 = 15;
/// All that someone of level 40 and dexterity 18 can carry (CAN_CARRY_N).
const HEADS: usize = 5 + 18 / 2 + 40 / 2;

#[test]
fn who_carries_many_heads_can_die() {
    let world = quiet_world("heads");
    edit(&world, "tinyworld.mob", DUMMY, |monster| {
        toughen(monster).replace("1d1+0", "10d10+100")
    });
    // It cannot be rented, as the pieces of a body that the server makes cannot.
    edit(&world, "tinyworld.obj", HEAD, |head| {
        let of_no_rent = head.replacen("\n3 0 500\n", "\n1 0 -1\n", 1);
        assert_ne!(of_no_rent, head);
        of_no_rent
    });
    god(&world);
    person(&world, COLLECTOR, |save| {
        fighter(save);
        (save.points.hit, save.points.max_hit) = (1, 10);
        save.home = ARENA;
    });
    let server = start(&world);
    let mut god = enter(&server, GOD);
    let mut collector = enter(&server, COLLECTOR);
    shown(&mut god, &format!("goto {ARENA}"));
    let load = format!("load obj {HEAD}\n").repeat(HEADS);
    let give = format!("give head {COLLECTOR}\n").repeat(HEADS);
    god.send(load + &give);
    shown(&mut god, "");
    let has = shown(&mut collector, "inventory");
    assert_eq!(
        collector.transcript().matches("gives you").count(),
        HEADS,
        "{has}"
    );
    collector.send("hit dummy");
    first(&mut collector, &["Pick one: "]);
    // They lie where the collector died, and the server goes on.
    let fell = shown(&mut god, "look");
    assert!(fell.contains("A bloody head lies here."), "{fell}");
    drop((god, collector));
    server.stop();
    close(world);
}

// ---- Patch 0154 ----------------------------------------------------------------------------

const DRINKER: &str = "propcdrinker";
/// "An irridescent stone", which anybody can hold and nobody can put away again.
const STONE: i32 = 5244;
/// "A golden potion", which shops sell.
const POTION: i32 = 3056;

/// The stone takes 300 hit points from the most that somebody can have, which leaves less than none
/// for a cure to give.
#[test]
fn a_potion_that_heals_kills_nobody() {
    let world = quiet_world("cure");
    join(&world);
    god(&world);
    person(&world, DRINKER, |save| {
        (save.points.hit, save.points.max_hit) = (20, 30);
        // Strong enough for the stone.
        save.abilities[0] = 16;
    });
    let server = start(&world);
    let mut god = enter(&server, GOD);
    let mut drinker = enter(&server, DRINKER);
    for (number, name) in [(STONE, "stone"), (POTION, "potion")] {
        shown(&mut god, &format!("load obj {number}"));
        shown(&mut god, &format!("give {name} {DRINKER}"));
    }
    shown(&mut drinker, "hold stone");
    let held = shown(&mut drinker, "equipment");
    let story = tail(&drinker.transcript(), 60);
    assert!(held.contains("irridescent stone"), "{story}");
    drinker.send("quaff potion");
    first(&mut drinker, &["You feel "]);
    drinker.send("score");
    drinker.send("save");
    let alive = first(&mut drinker, &["Saving.", "you are DEAD"]) == 0;
    assert!(alive, "{}", tail(&drinker.transcript(), 25));
    drop((god, drinker));
    server.stop();
    close(world);
}
