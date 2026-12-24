//! What is done in a pulse, four times in a second, and in which order (`game_loop` in main.c);
//! and what waits for its time: effects that count down, corpses that decay, rooms that move
//! people, a shutdown (events.c).
//!
//! `drive/pulse.c` has the server's loop and timers without the rest of the game.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::pulse::{Asked, Cpp, Fired, Heart};

/// `drive/pulse.c`, with the objects of the real server.
fn program() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("pulse", Build::Normal))
}

/// Any time.
const TIME: i64 = 1_750_000_000;

/// A whole pulse, in which `then` does what the game does for each timer. Which ones went off.
fn beat<H: Heart>(heart: &mut H, unix: i64, mut then: impl FnMut(&mut H, Fired)) -> Vec<u32> {
    let mut timers = Vec::new();
    let mut next = heart.beat(unix);
    while let Some(asked) = next {
        if let Asked::Fired(fired) = asked {
            timers.push(fired.timer);
            then(heart, fired);
        }
        next = heart.go();
    }
    timers
}

// ---- What patches 0091 and 0092 mended ---------------------------------------------------------

/// A death by one timer takes back the others of whoever died. The one that comes next must not go
/// off, and those after it must not wait for another hour.
#[test]
fn a_timer_that_is_taken_back_does_not_go_off() {
    let mut heart = Cpp::new(program());
    // Those of a pulse go off from the newest to the oldest, and those of a time like that too.
    type Ask = fn(&mut Cpp, u32);
    let kinds: [(&str, Ask); 2] = [
        ("pulse", |heart, timer| heart.queue(timer, 12)),
        ("time", |heart, timer| heart.clock(timer, TIME)),
    ];
    for (kind, ask) in kinds {
        for taken_back in [&[4][..], &[4, 3], &[1], &[4, 3, 2, 1]] {
            heart.start(11, TIME, false);
            (1..=5).for_each(|timer| ask(&mut heart, timer));
            let fired = beat(&mut heart, TIME, |heart, now| {
                if now.timer == 5 {
                    taken_back.iter().for_each(|timer| heart.cancel(*timer));
                    // In the memory of the last one, perhaps. It is for the pulse before.
                    heart.queue(6, 11);
                }
            });
            let mut others = vec![5, 4, 3, 2, 1];
            others.retain(|timer| !taken_back.contains(timer));
            assert_eq!(fired, others, "{kind}, {taken_back:?}");
            assert_eq!(heart.waiting(), [vec![6], vec![]], "{kind}, {taken_back:?}");
        }
    }
}

/// A spell that goes on starts its timer again and again, some of them in every pulse. Its label
/// was made anew each time, and the old one never given back.
#[test]
fn a_spell_that_goes_on_keeps_its_label() {
    assert_eq!(Cpp::new(program()).labels(100), 1);
}

/// The same in a game: a room carries a player into a death trap in the very pulse in which their
/// effects count down. The server has the sanitizers, and touches nothing that it has freed.
#[cfg(target_os = "linux")]
#[test]
fn a_death_ends_the_effects_that_come_next() {
    use conformance::lockstep::{Held, Outside};
    use conformance::playable::{PASSWORD, character, named};
    use conformance::save::Affect;
    use ephyra::Source;

    use crate::game::{GOD, god};
    use crate::sweep::{ARENA, edit, quiet_world};

    const VICTIM: &str = "propvictim";
    const CARRIES: i32 = 533;
    const TRAP: i32 = 540;
    /// A number that stands with the player's effects, and does nothing.
    const MARK: i32 = 12345;
    /// Pulses until the room carries on whoever has come in.
    const STAYS: i64 = 20;

    let world = quiet_world("carried");
    // The line with the zone, the flags and the kind of ground of a room.
    let ground = |room: &str, change: &dyn Fn(&str) -> String| {
        let (before, rest) = room
            .split_once("\n~\n")
            .expect("the end of the description");
        let (line, rest) = rest.split_once('\n').unwrap();
        format!("{before}\n~\n{}\n{rest}", change(line))
    };
    edit(&world, "tinyworld.wld", ARENA, |room| {
        room.replace("\nS\n", &format!("\nD2\n~\n~\n0 -1 {CARRIES}\nS\n"))
    });
    edit(&world, "tinyworld.wld", CARRIES, |room| {
        ground(room, &|_| format!("134 0 -1 {STAYS} {TRAP} 0 2"))
    });
    edit(&world, "tinyworld.wld", TRAP, |room| {
        ground(room, &|_| "134 2 2".into()) // DEATH
    });
    god(&world);
    let mut save = named(character(&mut Source::new(7, 30)), VICTIM);
    save.home = ARENA;
    save.objects.clear();
    save.points.moves = 100;
    save.conditions = [0, 24, 24]; // sober, to walk where they want to
    save.affects = [1, 4, 35]
        .map(|kind| Affect {
            kind,
            duration: 500,
            modifier: MARK,
            ..Affect::default()
        })
        .into();
    std::fs::write(world.save_path(VICTIM), save.encode()).unwrap();

    let outside = Outside {
        time: TIME as u64,
        seed: 1,
    };
    let (mut held, _) = Held::start(&world, Build::Sanitize, outside, None);
    let mut heard = [String::new(), String::new()];
    let mut pulses = |held: &mut Held, count: i64| {
        for _ in 0..count {
            let report = held.pulse();
            assert_eq!(
                report.ended,
                None,
                "{}",
                crate::sweep::report(&world.log(), "it ended")
            );
            for (heard, text) in heard.iter_mut().zip(report.heard) {
                *heard += &String::from_utf8_lossy(&text.unwrap().text);
            }
        }
        heard.each_mut().map(std::mem::take)
    };
    for (connection, who) in [GOD, VICTIM].into_iter().enumerate() {
        held.connect(false);
        pulses(&mut held, 2);
        for line in [who, PASSWORD, "", "1"] {
            held.send(connection, line);
            pulses(&mut held, 2);
        }
    }
    // The pulse that it is, and those of the timers of this kind whose label has this in it.
    let look = |held: &mut Held,
                pulses: &mut dyn FnMut(&mut Held, i64) -> [String; 2],
                kind: &str,
                label: &str| {
        held.send(0, &format!("events pulse {kind}"));
        let [said, _] = pulses(held, 2);
        let now = said
            .split("Pulse Events: (")
            .nth(1)
            .unwrap_or_else(|| panic!("{said}"));
        let now: i64 = now.split(')').next().unwrap().parse().unwrap();
        let ours = said.lines().filter(|line| line.contains(label));
        let at = ours.map(|line| line.split_whitespace().nth(1).unwrap().parse().unwrap());
        (now, at.collect::<Vec<i64>>())
    };
    let effects = format!(" {MARK} ");
    let (mut now, at) = look(&mut held, &mut pulses, "affect", &effects);
    assert!(at.len() == 3 && at == [at[0]; 3], "{at:?}");
    // Two pulses have begun since.
    let mut left = (at[0] - now).rem_euclid(300) - 2;
    if left < STAYS + 2 {
        pulses(&mut held, left + 2);
        (now, _) = look(&mut held, &mut pulses, "affect", &effects);
        left = (at[0] - now).rem_euclid(300) - 2;
    }
    pulses(&mut held, left - STAYS);
    held.send(1, "south");
    let [_, walked] = pulses(&mut held, 2);
    assert!(walked.contains("The Beach"), "{walked}");
    // The room is asked first: of two in one pulse, the timer that was started last is.
    assert_eq!(
        look(&mut held, &mut pulses, "teleport", &format!(" {CARRIES}")).1,
        [at[0]]
    );
    let [_, died] = pulses(&mut held, STAYS);
    assert!(died.contains("1] Enter the game"), "{died}");
    // Their effects do not count down any more, and the server goes on.
    assert!(
        look(&mut held, &mut pulses, "affect", &effects)
            .1
            .is_empty()
    );
    held.stop();
    assert_eq!(world.sanitizer_reports(), Vec::<String>::new());
    world.delete();
}
