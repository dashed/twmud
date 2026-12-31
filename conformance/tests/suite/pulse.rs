//! What is done in a pulse, four times in a second, and in which order (`game_loop` in main.c);
//! and what waits for its time: effects that count down, corpses that decay, rooms that move
//! people, a shutdown (events.c).
//!
//! `drive/pulse.c` has the server's loop and timers without the rest of the game.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use conformance::calendar::{self, Clock};
use conformance::compile::{Build, driver};
use conformance::pulse::rust::{Mistake, Rust};
use conformance::pulse::{Asked, Cpp, Fired, Heart};
use conformance::session;
use conformance::spock::{agrees, differs};
use conformance::typed;
use ephyra::{GenExt, gens};
use game::calendar::UnixTime;
use game::client::{Client, Standing};
use game::commands::LONGEST_LINE;
use game::pulse::{Event, Phase};
use game::random::Random;
use game::random::generators::Generators;
use game::world::live::Arena;
use serde_json::{Value, json};

use crate::{cover, not_in_the_model, reaches, spock_test};

mod whod;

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

/// How many timers wait in the whole world, through an hour with two players in it. The Rust server keeps them
/// in one table, which is quick as long as they are few.
#[test]
fn few_timers_wait_in_the_whole_world() {
    let mut game = session::Game::start(Build::Normal);
    game.start_again(1);
    for name in ["korbath", "azure"] {
        let client = game.make(name);
        game.types(client, "1");
    }
    let waiting = |game: &mut session::Game| -> usize {
        let counts = game.ask("timers");
        counts.iter().map(|n| n.parse::<usize>().unwrap()).sum()
    };
    let at_the_start = waiting(&mut game);
    // An hour of the game is 75 seconds.
    let most = (0..48)
        .map(|_| {
            game.see("run 299");
            game.see("hour");
            waiting(&mut game)
        })
        .max();
    game.end();
    println!("{at_the_start} at the start, {most:?} at most");
    assert!(at_the_start > 0 && most < Some(1_000), "{most:?}");
}

// ---- What patches 0091, 0092 and 0118 mended ---------------------------------------------------

/// The game stands still until the name server answers, so nobody's name is looked up when they
/// connect, unless a god wants the names.
#[test]
fn whoever_connects_does_not_stop_the_game() {
    let calls = Cpp::new(program()).callers();
    assert_eq!(&calls[..5], &[0, 0, 1, 1, 0]);

    // The full game still speaks to one who takes just one byte at a time.
    let mut heard = Vec::new();
    let mut sent = 0;
    Client::turned_away()
        .write_now(
            |bytes| {
                heard.push(i64::from(bytes[0]));
                Ok::<usize, ()>(1)
            },
            |n| sent += n,
        )
        .unwrap();
    assert_eq!(calls[5], sent as i64);
    assert_eq!(&calls[6..], heard.as_slice());
}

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

/// An aura kills somebody, whose program takes the one who cast it out of the game. That ends the
/// aura, which knows nothing of it and asks for its next turn.
#[test]
fn a_spell_that_ended_in_its_turn_has_no_other() {
    assert_eq!(Cpp::new(program()).ends(), [0, 1, 0]);
}

/// The timers of a game: a room carries a player into a death trap in the very pulse in which their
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

// ---- The loop in Rust --------------------------------------------------------------------------

/// All that is asked for in a pulse, when nobody does anything.
fn parts(heart: &mut impl Heart, unix: i64) -> Vec<Asked> {
    let first = heart.beat(unix);
    std::iter::successors(first, |_| heart.go()).collect()
}

/// What is done in a pulse depends on nothing but its number in the hour. So this is all: each of
/// the 300, twice, with one timer for each and one for each second.
#[test]
fn each_pulse_of_the_hour_has_the_same_parts_in_the_same_order() {
    let mut cpp = Cpp::new(program());
    let mut rust = Rust::new(Mistake::None);
    cpp.start(0, TIME, true);
    rust.start(0, TIME, true);
    for pulse in 1..=600 {
        let heart: [&mut dyn Heart; 2] = [&mut cpp, &mut rust];
        for heart in heart {
            heart.queue(pulse, i64::from(pulse));
            if pulse % 4 == 0 {
                heart.clock(1_000 + pulse, TIME + i64::from(pulse / 4));
            }
        }
        let unix = TIME + i64::from(pulse / 4);
        let rust_parts = parts(&mut rust, unix);
        let cpp_parts = parts(&mut cpp, unix);
        assert_eq!(rust_parts, cpp_parts, "pulse {pulse}");
    }
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "pulse::each_pulse_of_the_hour_has_the_same_parts_in_the_same_order";
    let loops = [
        "healing, hunger, idle players",
        "mob fight delay",
        "lightning",
        "queued events",
        "mobs act",
        "drain life",
        "fights",
    ];
    let obs: Vec<_> = loops
        .iter()
        .map(|name| {
            Observation::paired(
                "loop",
                *name,
                TEST,
                format!("loop:{name}"),
                "pulse_600",
                "parts_order_matched_600",
                "parts_order_matched_600",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// What came of one thing that the loop asked for: what the calendar did if it was the hour, and
/// what the rest of the game drew if it was not.
#[derive(Debug, PartialEq)]
struct Done {
    asked: Asked,
    hour: Option<calendar::Answer>,
    drawn: Vec<i32>,
}

/// A whole pulse of a server. The rest of the game is not there. In its place, each part of the
/// pulse draws a number, a fight one more from the second generator, and a timer asks for itself
/// again.
fn a_pulse(
    heart: &mut impl Heart,
    game: &mut (impl calendar::Clock + Random),
    unix: i64,
) -> Vec<Done> {
    let mut all = Vec::new();
    let mut next = heart.beat(unix);
    while let Some(asked) = next {
        let (mut hour, mut drawn) = (None, Vec::new());
        match &asked {
            Asked::Part(part) if part.starts_with("Hour") => {
                let answer = game.hour(&[]);
                assert_eq!(
                    calendar::hour_of(answer.state.unix),
                    calendar::hour_of(unix)
                );
                hour = Some(answer);
            }
            Asked::Part(part) => {
                drawn.push(game.number(1, 100));
                if part.starts_with("Fights") {
                    drawn.push(game.percent());
                }
            }
            Asked::Fired(fired) => {
                drawn.push(game.number(1, 100));
                heart.again(fired.timer + 3, fired.pulse);
            }
        }
        all.push(Done { asked, hour, drawn });
        next = heart.go();
    }
    all
}

/// The loop, the calendar and both generators together, as a server has them that starts at this
/// time: `game_loop`, `weather.c` and `random` of the C library on one side, `game` on the other.
/// Nothing but the time is given to both, and all that they do and draw is the same.
#[test]
#[cfg(target_env = "gnu")]
fn whole_hours_from_one_seed_are_the_same_in_rust() {
    let calendars = driver("calendar", Build::Normal);
    let year = 12 * 30 * 24 * calendar::HOUR;
    let mut skies = BTreeSet::new();
    // Any time, and the last evening of a year.
    for start in [TIME, calendar::EPOCH + 40 * year - 5 * calendar::HOUR] {
        let (mut heart, mut game) = (Cpp::new(program()), calendar::Cpp::new(&calendars));
        let mut right = Rust::new(Mistake::None);
        let mut calendar = calendar::rust::Rust::new(calendar::rust::Mistake::None);
        let started = game.serve(start);
        assert_eq!(calendar.serve(start), started);
        heart.start(started.pulse_at_a_start, start, true);
        right.start(started.pulse_at_a_start, start, true);
        for timer in 1..=3 {
            heart.queue(timer, 40);
            right.queue(timer, 40);
        }
        let mut drawn = 0;
        for pulse in 1..=12 * 300 {
            let unix = start + pulse / 4;
            let original = a_pulse(&mut heart, &mut game, unix);
            let ours = a_pulse(&mut right, &mut calendar, unix);
            for (ours, original) in ours.iter().zip(&original) {
                assert_eq!(ours, original, "pulse {pulse}, after {drawn} numbers");
                let hour = original.hour.as_ref();
                drawn += original.drawn.len() as i64 + hour.map_or(0, |hour| hour.state.drawn);
                skies.extend(hour.map(|hour| hour.state.weather[2]));
            }
            assert_eq!(ours.len(), original.len(), "pulse {pulse}");
        }
        println!("{drawn} numbers in 12 hours from {start}");
    }
    assert!(skies.len() > 1, "always the same sky: {skies:?}");
}

/// Something that the game does, or that happens to it.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// Ask for a timer so many pulses ahead.
    Queue(i64),
    /// Ask for one so many seconds ahead.
    Clock(i64),
    /// What has just gone off is wanted again, so many pulses ahead.
    Again(i64),
    /// Take back the one that is at this place among those that wait.
    Cancel(usize),
    /// What that one is for leaves the game.
    Leaves(usize),
    Types(u8),
    Delay(u8, i32),
    Reads(u8, bool),
    /// Somebody sets the clock of the machine.
    Sets(i64),
    /// The game has done what it was asked for last. If the pulse is over, the next one begins.
    Go,
    /// The same, until a timer goes off, or two pulses are over.
    ToTimer,
    /// So many whole pulses in which nobody does anything.
    Pulses(u32),
}

/// What histories must have had, each in one of a hundred at least.
const SEEN: [&str; 15] = [
    "two of one pulse go off",
    "two of one time go off",
    "the clock jumps over two times",
    "a timer asks for another",
    "one is asked for this very pulse",
    "one is asked for an hour ahead or more",
    "one is asked for a pulse that was",
    "a timer takes back the next one",
    "a timer ends what the next one is for",
    "one waits into the next hour",
    "the clock goes back",
    "a client that is behind misses a turn",
    "a client reads again",
    "a client is given up",
    "a command makes a player wait",
];

/// What came of an act: all that the loop asked for, and the timers that wait then.
type Came = (Vec<Asked>, [Vec<u32>; 2]);

/// A loop, with what a history needs to know of it.
struct Game<H> {
    heart: H,
    /// The pulses since the start of the hour in which the server started.
    tick: i64,
    /// How far the clock was set, and the time when this pulse began.
    set: i64,
    now: i64,
    /// A pulse goes on.
    busy: bool,
    /// The timer that goes off, until it is wanted again.
    fired: Option<u32>,
    timers: u32,
    /// For which time each of those of the clock was asked.
    due: BTreeMap<u32, i64>,
    lines: u32,
    connected: [bool; 2],
    behind: [bool; 2],
    seen: BTreeSet<&'static str>,
}

impl<H: Heart> Game<H> {
    fn new(mut heart: H, pulse: i64) -> Game<H> {
        heart.start(pulse, TIME, true);
        Game {
            heart,
            tick: pulse,
            set: 0,
            now: TIME,
            busy: false,
            fired: None,
            timers: 0,
            due: BTreeMap::new(),
            lines: 0,
            connected: [true; 2],
            behind: [false; 2],
            seen: BTreeSet::new(),
        }
    }

    /// A number for another timer.
    fn timer(&mut self) -> u32 {
        self.timers += 1;
        if self.fired.is_some() {
            self.seen.insert("a timer asks for another");
        }
        self.timers
    }

    /// The pulse of the hour that is so far ahead.
    fn pulse(&mut self, ahead: i64) -> i64 {
        let pulse = self.tick % 300;
        self.seen.insert(match ahead {
            0 => "one is asked for this very pulse",
            300.. => "one is asked for an hour ahead or more",
            ..0 => "one is asked for a pulse that was",
            _ if pulse + ahead >= 300 => "one waits into the next hour",
            _ => return pulse + ahead,
        });
        pulse + ahead
    }

    /// The timer at this place among those that wait.
    fn waits(&mut self, place: usize) -> Option<u32> {
        let all = self.heart.waiting().concat();
        all.get(place % all.len().max(1)).copied()
    }

    fn next(&mut self) -> Option<Asked> {
        let next = if self.busy {
            self.heart.go()
        } else {
            self.tick += 1;
            self.now = TIME + self.set + self.tick / 4;
            self.heart.beat(self.now)
        };
        self.busy = next.is_some();
        let last = self.fired.take();
        match &next {
            Some(Asked::Fired(fired)) => {
                self.fired = Some(fired.timer);
                let due = |timer| self.due.get(&timer);
                self.seen
                    .insert(match last.map(|last| (due(last), due(fired.timer))) {
                        Some((None, None)) => "two of one pulse go off",
                        Some((Some(a), Some(b))) if a == b => "two of one time go off",
                        Some((Some(_), Some(_))) => "the clock jumps over two times",
                        _ => return next,
                    });
            }
            Some(Asked::Part(part)) => {
                let (part, who) = part.split_once(' ').expect("a part, and then more");
                let place = usize::from(who.starts_with('2'));
                match part {
                    "Closed" => {
                        self.connected[place] = false;
                        self.seen.insert("a client is given up");
                    }
                    "Changes" if self.behind[place] => {
                        self.seen.insert("a client that is behind misses a turn");
                    }
                    _ => {}
                }
            }
            None => {}
        }
        next
    }

    fn act(&mut self, act: Act) -> Came {
        let on_line = |who: u8| self.connected[usize::from(who) - 1];
        let mut asked = Vec::new();
        match act {
            Act::Queue(ahead) => {
                let (timer, pulse) = (self.timer(), self.pulse(ahead));
                self.heart.queue(timer, pulse);
            }
            Act::Clock(seconds) => {
                let timer = self.timer();
                self.due.insert(timer, self.now + seconds);
                self.heart.clock(timer, self.now + seconds);
            }
            Act::Again(ahead) => {
                if self.fired.is_some() {
                    let (timer, pulse) = (self.timer(), self.pulse(ahead));
                    self.heart.again(timer, pulse);
                    self.fired = None;
                }
            }
            Act::Cancel(place) | Act::Leaves(place) => {
                let is_next = self.fired.is_some() && self.waits(0) == self.waits(place);
                if let Some(timer) = self.waits(place) {
                    if let Act::Cancel(_) = act {
                        self.heart.cancel(timer);
                        is_next.then(|| self.seen.insert("a timer takes back the next one"));
                    } else {
                        self.heart.leaves(timer);
                        is_next.then(|| self.seen.insert("a timer ends what the next one is for"));
                    }
                }
            }
            Act::Types(who) if on_line(who) => {
                self.lines += 1;
                self.heart.types(who, self.lines);
            }
            Act::Delay(who, pulses) if on_line(who) => {
                self.heart.delay(who, pulses);
                self.seen.insert("a command makes a player wait");
            }
            Act::Reads(who, does) if on_line(who) => {
                self.heart.reads(who, does);
                if std::mem::replace(&mut self.behind[usize::from(who) - 1], !does) && does {
                    self.seen.insert("a client reads again");
                }
            }
            Act::Types(_) | Act::Delay(..) | Act::Reads(..) => {}
            Act::Sets(seconds) => {
                self.set += seconds;
                if seconds < 0 {
                    self.seen.insert("the clock goes back");
                }
            }
            Act::Go => asked.extend(self.next()),
            Act::ToTimer => {
                let mut pulses = 0;
                while pulses < 2 && !matches!(asked.last(), Some(Asked::Fired(_))) {
                    match self.next() {
                        Some(next) => asked.push(next),
                        None => pulses += 1,
                    }
                }
            }
            Act::Pulses(count) => {
                while self.busy {
                    asked.extend(self.next());
                }
                for _ in 0..count {
                    asked.extend(self.next());
                    while self.busy {
                        asked.extend(self.next());
                    }
                }
            }
        }
        (asked, self.heart.waiting())
    }
}

fn history() -> impl GenExt<Value = Vec<Act>> {
    let ahead = || {
        gens::frequency(vec![
            (6, gens::int(0i64..=2).boxed()),
            (1, gens::int(297i64..=303).boxed()),
            (1, gens::int(-1_000i64..=1_000).boxed()),
        ])
    };
    let place = || gens::int(0usize..=3);
    let who = || gens::int(1u8..=2);
    let seconds = gens::frequency(vec![
        (4, gens::int(1i64..=3).boxed()),
        (1, gens::int(-100i64..=100).boxed()),
    ]);
    gens::vec(gens::frequency(vec![
        (5, ahead().map(Act::Queue).boxed()),
        (4, gens::int(1i64..=2).map(Act::Clock).boxed()),
        (3, ahead().map(Act::Again).boxed()),
        (3, place().map(Act::Cancel).boxed()),
        (2, place().map(Act::Leaves).boxed()),
        (2, who().map(Act::Types).boxed()),
        (
            1,
            (who(), gens::int(-1..=4))
                .map(|(who, n)| Act::Delay(who, n))
                .boxed(),
        ),
        (
            2,
            (who(), gens::bool())
                .map(|(who, does)| Act::Reads(who, does))
                .boxed(),
        ),
        (2, seconds.map(Act::Sets).boxed()),
        (4, gens::constant(Act::Go).boxed()),
        (8, gens::constant(Act::ToTimer).boxed()),
        (
            2,
            gens::pick_from(vec![1, 1, 2, 2, 3, 118, 119, 120, 296])
                .map(Act::Pulses)
                .boxed(),
        ),
    ]))
    .len(1..=60)
}

/// Whatever the game asks for, takes back and does, both loops ask it for the same after each act,
/// and the same timers wait. Some go on until all have gone off, or were taken back.
#[test]
fn every_history_is_the_same_in_rust() {
    let mut cpp = Some(Cpp::new(program()));
    let inputs = (
        gens::pick_from(vec![0i64, 1, 150, 296, 297, 298, 299]),
        history(),
        gens::int(0..=9).map(|n| n == 0),
    );
    reaches(&SEEN, 400, inputs, |(pulse, acts, to_the_end)| {
        let mut left = Game::new(cpp.take().unwrap_or_else(|| Cpp::new(program())), pulse);
        let mut right = Game::new(Rust::new(Mistake::None), pulse);
        // The last pulse is over, or an hour goes by in which everything goes off that waits still.
        let end = if to_the_end {
            [Act::Sets(1_000), Act::Pulses(300)]
        } else {
            [Act::Sets(0), Act::Pulses(0)]
        };
        for (n, act) in acts.into_iter().chain(end).enumerate() {
            assert_eq!(right.act(act), left.act(act), "{n}: {act:?}");
        }
        assert!(!to_the_end || right.heart.waiting().concat().is_empty());
        for seen in SEEN {
            cover(right.seen.contains(seen), seen);
        }
        cpp = Some(left.heart);
    });
}

/// A client that reads nothing has no turn, and is given up after 120 pulses in a row. If it reads
/// just before, the count starts again. The other player has a turn in each of these pulses.
#[test]
fn a_client_that_does_not_read_is_given_up_and_nobody_waits_for_it() {
    let patience = u32::from(Client::PATIENCE);
    for (pulses, given_up) in [(1, false), (patience - 1, false), (patience, true)] {
        let play = |heart: &mut dyn Heart| {
            let mut asked = Vec::new();
            let mut line = 0;
            let mut pulse = |heart: &mut dyn Heart| {
                line += 1;
                heart.types(2, line);
                let mut next = heart.beat(TIME);
                while let Some(part) = next {
                    asked.push(part);
                    next = heart.go();
                }
            };
            heart.start(0, TIME, true);
            for _ in 0..if given_up { 1 } else { 3 } {
                heart.types(1, 7);
                heart.reads(1, false);
                (0..pulses).for_each(|_| pulse(heart));
                if !given_up {
                    heart.reads(1, true);
                }
                pulse(heart);
            }
            asked
        };
        let rust = play(&mut Rust::new(Mistake::None));
        assert_eq!(rust, play(&mut Cpp::new(program())), "{pulses} pulses");
        let count = |start: &str| {
            let is = |asked: &Asked| matches!(asked, Asked::Part(part) if part.starts_with(start));
            rust.iter().filter(|asked| is(asked)).count()
        };
        // Its lines are carried out when it has read all.
        let rounds = if given_up { [1, 0, 1] } else { [0, 3, 3] };
        let turns = ["Closed 1", "Commands 1", "Commands 2"].map(count);
        let [closed, slow, all] = rounds;
        assert_eq!(
            turns,
            [closed, slow, all * (pulses as usize + 1)],
            "{pulses} pulses"
        );
    }
}

// ---- What is kept for a client -----------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Net {
    Tells(usize),
    Types(usize),
    /// The client takes so many bytes, or all that there is.
    Takes(usize),
    /// So many pulses go by.
    Pulses(u32),
}

/// Whatever is told, typed and taken, and in pieces of any size: the text arrives whole and in
/// order, and so do the lines; what is kept has a bound; and a client is given up after 120
/// pulses in a row, or if too much waits, and never else.
#[test]
fn what_a_client_is_sent_arrives_whole_or_it_is_given_up() {
    const MAX_TEXT: usize = 1_100_000;
    const PERIOD: usize = 256;
    const SEEN: [&str; 6] = [
        "part of a text is taken",
        "more is told while the client is behind",
        "the client is not behind any more",
        "it is given up after 120 pulses",
        "it is given up with too much text",
        "a line has no room",
    ];
    let bytes = || {
        gens::frequency(vec![
            (3, gens::int(0usize..=5).boxed()),
            (3, gens::int(0usize..=5_000).boxed()),
            (1, gens::int(0usize..=400_000).boxed()),
        ])
    };
    let acts = gens::vec(gens::frequency(vec![
        (3, bytes().map(Net::Tells).boxed()),
        (
            1,
            gens::int(700_000usize..=MAX_TEXT).map(Net::Tells).boxed(),
        ),
        (3, bytes().map(Net::Types).boxed()),
        (3, bytes().map(Net::Takes).boxed()),
        (4, gens::int(1u32..=3).map(Net::Pulses).boxed()),
        (1, gens::int(100u32..=130).map(Net::Pulses).boxed()),
    ]))
    .len(1..=60);

    // The byte stream starts again at zero after 256 steps. Keep enough of it to take
    // even the longest text at any offset in that cycle.
    let mut byte = 0u8;
    let raw: Vec<_> = (0..MAX_TEXT + PERIOD - 1)
        .map(|_| {
            byte = byte.wrapping_mul(5).wrapping_add(1);
            byte
        })
        .collect();
    assert_eq!(raw[PERIOD - 1], 0);
    let letters: Vec<_> = raw.iter().map(|&byte| b'a' + byte % 26).collect();

    reaches(&SEEN, 2_000, acts, |acts| {
        let mut client = Client::new();
        // All that was ever told and typed, and how much of it arrived. Each byte is another one
        // than those near it.
        let (mut told, mut taken) = (Vec::new(), Vec::new());
        let (mut typed, mut done) = (Vec::new(), 0);
        let mut behind = 0;
        // Typed input consumes its whole share, even when a line is turned away.
        let mut offset = 0;
        let mut next = |length: usize| {
            let start = offset;
            offset = (start + length) % PERIOD;
            start..start + length
        };
        let mut seen = BTreeSet::new();
        'acts: for act in acts {
            match act {
                Net::Tells(length) => {
                    let text = &raw[next(length)];
                    client.tell(text);
                    told.extend_from_slice(text);
                    if client.is_behind() {
                        seen.insert("more is told while the client is behind");
                    }
                }
                Net::Types(length) => {
                    for line in letters[next(length)].chunks(LONGEST_LINE) {
                        let line = typed::line(line);
                        match client.typed(line.clone()) {
                            Ok(()) => typed.push(line),
                            Err(back) => {
                                assert_eq!(back, line);
                                seen.insert("a line has no room");
                                break;
                            }
                        }
                    }
                }
                Net::Takes(most) => {
                    let bytes = most.min(client.unread().len());
                    let was_behind = client.is_behind();
                    taken.extend_from_slice(&client.unread()[..bytes]);
                    client.took(bytes);
                    if bytes > 0 && client.is_behind() {
                        seen.insert("part of a text is taken");
                    }
                    if was_behind && !client.is_behind() {
                        seen.insert("the client is not behind any more");
                    }
                }
                Net::Pulses(count) => {
                    for _ in 0..count {
                        let was_behind = client.is_behind();
                        let line = client.turn();
                        assert!(line.is_none() || !was_behind, "a turn without the text");
                        if let Some(line) = line {
                            assert_eq!(line, typed[done]);
                            done += 1;
                        } else {
                            assert!(was_behind || done == typed.len(), "a line that waits");
                        }
                        client.send(|text| text);
                        let waits = told.len() - taken.len();
                        behind = if client.is_behind() { behind + 1 } else { 0 };
                        let too_long = behind >= u32::from(Client::PATIENCE);
                        let too_much = client.is_behind() && waits > Client::MOST_UNREAD;
                        let given_up = client.standing() == Standing::GivenUp;
                        assert_eq!(given_up, too_long || too_much, "{behind} {waits}");
                        if given_up {
                            seen.insert(if too_long {
                                "it is given up after 120 pulses"
                            } else {
                                "it is given up with too much text"
                            });
                            break 'acts;
                        }
                        let most = Client::MOST_UNREAD + Client::MOST_TYPED;
                        assert!(client.backlog() <= most, "{} bytes", client.backlog());
                    }
                }
            }
            // What arrived and what was sent is the beginning of what was told.
            assert!(told.starts_with(&taken));
            assert!(told[taken.len()..].starts_with(client.unread()));
        }
        for what in SEEN {
            cover(seen.contains(what), what);
        }
    });
}

/// The C++ server throws away what does not fit into the connection, and nobody hears of it:
/// `write_to_descriptor` in comm.c. Here all of it waits.
#[test]
fn a_million_bytes_at_once_are_lost_only_in_the_cpp_server() {
    let mut cpp = Cpp::new(program());
    cpp.start(0, TIME, false);
    let [came, wrong] = cpp.flood(1);
    assert!((1_000..1_000_000).contains(&came), "{came} bytes");
    assert_eq!(wrong, 0);

    let mut client = Client::new();
    (0..1_000).for_each(|_| client.tell(&[b'.'; 1_000]));
    assert!(client.send(|text| text));
    assert_eq!(client.standing(), Standing::Behind(1));
    assert_eq!(client.unread().len(), 1_000_000);
}

/// A timer of the game is for a handle of the world. When a corpse has gone and the next one has come,
/// the timer of the first does nothing to the second, whose own goes off when it is due.
#[test]
fn a_timer_does_not_find_what_came_later() {
    let mut things = Arena::default();
    let mut heart = game::pulse::Heart::start(UnixTime(TIME));
    let first = things.insert("the corpse of a rat").unwrap();
    heart.in_pulses(3, first);
    things.remove(first);
    let second = things.insert("the corpse of a cat").unwrap();
    heart.in_pulses(5, second);

    let mut seen = Vec::new();
    for pulse in 1..=6 {
        heart.begin(UnixTime(TIME));
        while let Some(event) = heart.advance(|thing| things.get(*thing).is_some()) {
            if let Event::Timer { what, .. } = event {
                seen.push((pulse, *things.get(what).unwrap()));
            }
        }
    }
    assert_eq!(seen, [(5, "the corpse of a cat")]);
    assert!(heart.timers().is_empty());
}

/// A hundred players act in each pulse and read of it, and one of them never reads anything. The
/// others have a turn in each pulse all the same. Prints what this one costs.
#[test]
fn one_slow_client_among_a_hundred_costs_little() {
    let play = |slow: Option<usize>| {
        let mut heart = game::pulse::Heart::<()>::start(UnixTime(TIME));
        let mut clients: Vec<_> = (0..100).map(|_| Some(Client::new())).collect();
        let (mut turns, mut most, mut times) = (vec![0; 100], 0, Vec::new());
        for _ in 0..300 {
            let start = Instant::now();
            heart.begin(UnixTime(TIME));
            while let Some(event) = heart.advance(|()| true) {
                for (who, place) in clients.iter_mut().enumerate() {
                    let Some(client) = place else { continue };
                    match event {
                        Event::Phase(Phase::Input) => {
                            // A line that has no room stays with the system.
                            let _ = client.typed(typed::line(b"look"));
                        }
                        Event::Phase(Phase::Commands) if client.turn().is_some() => {
                            turns[who] += 1;
                            client.tell(&[b'.'; 1_000]);
                        }
                        Event::Phase(Phase::Output) => {
                            client.send(|text| text);
                            if slow != Some(who) {
                                client.took(client.unread().len());
                            }
                        }
                        Event::Phase(Phase::Changes) => {
                            if client.standing() == Standing::GivenUp {
                                *place = None;
                            }
                        }
                        // Whatever the world does, everybody hears of it.
                        Event::Phase(Phase::MonstersRecover) => client.tell(&[b'!'; 1_000]),
                        _ => {}
                    }
                }
            }
            times.push(start.elapsed());
            let kept = clients.iter().flatten().map(Client::backlog).max();
            most = most.max(kept.unwrap());
        }
        times.sort();
        let who = if slow.is_some() {
            "one is slow"
        } else {
            "all read"
        };
        println!(
            "{who}: a pulse takes {:?}, the longest {:?}; at most {most} bytes for one client",
            times[times.len() / 2],
            times[times.len() - 1],
        );
        (turns, most)
    };
    let (turns, all_read) = play(None);
    assert_eq!(turns, [300; 100]);
    // What the world said after the output of a pulse.
    assert_eq!(all_read, 1_000);
    let (turns, one_is_slow) = play(Some(42));
    let slow = |who| if who == 42 { 1 } else { 300 };
    assert_eq!(turns, (0..100).map(slow).collect::<Vec<_>>());
    // What came of its one command, what the world said in each pulse until it is given up, and all
    // the lines but the first.
    let pulses = usize::from(Client::PATIENCE) - 1;
    let lines = (pulses - 1) * b"look\n".len();
    assert_eq!(one_is_slow, 1_000 + pulses * 1_000 + lines);
}

// ---- Would a mistake be noticed? ----------------------------------------------------------------

/// What came of one timer in a small game: it went off, somebody was hurt, and they have so many
/// hit points left.
#[derive(Clone, Debug, PartialEq)]
struct Blow {
    fired: Fired,
    /// Each number that was drawn for it, and which one it was since the start.
    drawn: Vec<(u32, i32)>,
    left: i32,
}

/// Six timers, each of which hurts the same person for `number(0, 3)` hit points. The first two are
/// due together, and the third takes back the fourth. If `twice` names a timer, a number is drawn
/// for it once more, and that one counts.
fn blows(heart: &mut dyn Heart, random: &mut dyn Random, twice: Option<u32>) -> Vec<Blow> {
    heart.start(0, TIME, false);
    for (timer, pulse) in [(1, 2), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6)] {
        heart.queue(timer, pulse);
    }
    let (mut count, mut left) = (0, 100);
    let mut blows = Vec::new();
    for _ in 0..6 {
        let mut next = heart.beat(TIME);
        while let Some(asked) = next {
            let Asked::Fired(fired) = asked else {
                panic!("only timers were asked for: {asked:?}")
            };
            if fired.timer == 3 {
                heart.cancel(4);
            }
            let draws = if twice == Some(fired.timer) { 2 } else { 1 };
            let drawn: Vec<_> = (0..draws)
                .map(|_| {
                    count += 1;
                    (count, random.number(0, 3))
                })
                .collect();
            left -= drawn.last().unwrap().1;
            blows.push(Blow { fired, drawn, left });
            next = heart.go();
        }
    }
    blows
}

/// Two timers of one deadline exchanged, one fired that was taken back, and one number drawn
/// twice: each shows at the first event that is wrong, also in a game that ends with the same hit
/// points as the right one.
#[test]
fn each_mistake_shows_at_the_first_wrong_event() {
    let random = driver("random", Build::Normal);
    let rust = |mistake, twice, seed| {
        let mut random = Generators::at(UnixTime(seed));
        blows(&mut Rust::new(mistake), &mut random, twice)
    };
    let end = |blows: &[Blow]| blows.last().unwrap().left;
    for (mistake, twice, first, what) in [
        (Mistake::TiesSwapped, None, 0, 1),
        (Mistake::CancelledFires, None, 3, 4),
        (Mistake::None, Some(5), 3, 5),
    ] {
        // A game in which it is not seen at the end.
        let seed = (TIME..TIME + 1_000)
            .find(|&seed| end(&rust(mistake, twice, seed)) == end(&rust(Mistake::None, None, seed)))
            .expect("a game that ends the same");
        // On a Mac, the C library has other numbers.
        let mut numbers: Box<dyn Random> = if cfg!(target_env = "gnu") {
            let mut cpp = conformance::random::Cpp::new(&random);
            cpp.seed(seed as u32, UnixTime(seed));
            Box::new(cpp)
        } else {
            Box::new(Generators::at(UnixTime(seed)))
        };
        let original = blows(&mut Cpp::new(program()), &mut *numbers, None);
        let order: Vec<u32> = original.iter().map(|blow| blow.fired.timer).collect();
        assert_eq!(order, [2, 1, 3, 5, 6]);
        assert_eq!(rust(Mistake::None, None, seed), original);

        let wrong = rust(mistake, twice, seed);
        assert_eq!(end(&wrong), end(&original), "{mistake:?} {twice:?}");
        let difference = (0..original.len()).find(|&n| wrong[n] != original[n]);
        assert_eq!(difference, Some(first), "{mistake:?} {twice:?}: {wrong:#?}");
        assert_eq!(wrong[first].fired.timer, what);
    }
}

// ---- The models ---------------------------------------------------------------------------------

/// spec/timers_driven.slow picks what is asked for, taken back and let go off, and the timers of
/// each loop must be where the model is after every step. A loop with a mistake is noticed.
#[test]
fn both_timers_follow_the_model() {
    spock_test("spec/timers_driven.slow")
        .driver("timers-driver", env!("CARGO_BIN_EXE_timers-driver"))
        .env("PULSE", program())
        .gives(&[
            agrees("timers_cpp"),
            agrees("timers_rust"),
            differs("timers_ties_swapped", "rust::State::go", &["told", "waits"]),
            differs("timers_cancelled_fires", "rust::State::cancel", &["waits"]),
        ]);

    spock_test("spec/room_magic.spock")
        .driver("timers-driver", env!("CARGO_BIN_EXE_timers-driver"))
        .env("PULSE", program())
        .gives(&[
            agrees("preparing_cpp"),
            agrees("preparing_rust"),
            agrees("ambush_cpp"),
            agrees("ambush_rust"),
            differs("ambush_too_soon", "Spell::begin", &["running", "waiting"]),
            differs("preparation_still_linked", "Spell::lose_room", &["linked"]),
            differs("preparation_not_renewed", "Spell::finish", &["waiting"]),
            agrees("probe_joined"),
            agrees("probe_target_gone"),
            differs(
                "probe_without_help",
                "Spell::expire",
                &["ended", "frees", "linked", "waiting"],
            ),
            agrees("forest_cpp"),
            agrees("forest_rust"),
            agrees("aura_cpp"),
            agrees("aura_rust"),
            differs("aura_left_behind", "Spell::lose_room", &["ended"]),
            differs("aura_not_renewed", "Spell::finish", &["waiting"]),
        ]);

    let walks = spock_test("spec/room_timers.spock")
        .driver("timers-driver", env!("CARGO_BIN_EXE_timers-driver"))
        .env("ROOM_TIMERS", driver("room_timers", Build::Normal))
        .gives(&[
            agrees("river_cpp"),
            agrees("river_rust"),
            agrees("teleport_cpp"),
            agrees("teleport_rust"),
            differs("no_look", "Current::rides", &["looks"]),
            differs("too_late", "Current::replaces", &["waiting"]),
            agrees("river_file_cpp"),
            agrees("river_file_rust"),
            agrees("teleport_file_cpp"),
            agrees("teleport_file_rust"),
            differs("old_after_read", "Current::reads_again", &["waiting"]),
        ]);
    for side in ["file", "reading"] {
        for kind in ["river", "teleport"] {
            let args = format!("--rooms-{kind}-{side}");
            walks.assert_often(&args, 10, &["reads_again", "rearms"]);
            if kind == "teleport" {
                walks.assert_often(&args, 5, &["clears"]);
            }
        }
    }
    for side in ["cpp", "rust"] {
        for kind in ["river", "teleport"] {
            let args = format!("--rooms-{kind}-{side}");
            walks.assert_often(&args, 20, &["rides", "rebuild", "repeats", "blocked"]);
            if side == "rust" {
                walks.assert_often(&args, 10, &["returns", "replaces"]);
            }
        }
    }
}

/// What the loop does in each of these pulses, in the steps of spec/pulse/Pulse.tla. Both players
/// type a line before each. The client of the first one stops before each of these pulses, and
/// reads again before each of those.
fn recording(heart: &mut dyn Heart, pulses: u32, stops: &[u32], again: &[u32]) -> Vec<Value> {
    let both = |of: [bool; 2]| json!({"p1": of[0], "p2": of[1]});
    let mut on = [true; 2];
    let mut trace =
        vec![json!({"state": {"part": "over", "on": both(on), "news": both([false; 2])}})];
    heart.start(0, TIME, true);
    for pulse in 0..pulses {
        for who in (1..=2).filter(|who| on[*who - 1]) {
            heart.types(who as u8, pulse);
        }
        if stops.contains(&pulse) {
            heart.reads(1, false);
            let state = json!({"waits": both([true, false])});
            trace.push(json!({"action": "StopsReading", "params": ["p1"], "state": state}));
        }
        if again.contains(&pulse) {
            heart.reads(1, true);
            trace.push(json!({"action": "ReadsAgain", "params": ["p1"]}));
        }
        // For whom each part is, as it comes.
        let mut parts: Vec<(String, [bool; 2])> = Vec::new();
        let mut next = heart.beat(TIME);
        while let Some(Asked::Part(part)) = next {
            let (name, who) = part.split_once(' ').unwrap();
            let who = usize::from(who.starts_with('2'));
            if name == "Closed" {
                on[who] = false;
            } else {
                if parts.last().is_none_or(|(last, _)| last != name) {
                    parts.push((name.to_owned(), [false; 2]));
                }
                parts.last_mut().unwrap().1[who] = true;
            }
            next = heart.go();
        }
        for (name, whose) in parts {
            let state = match name.as_str() {
                "Commands" => json!({"part": "commands", "turn": both(whose)}),
                // There was something new for everybody, and still is if it was not sent.
                "Output" => {
                    let news = [0, 1].map(|n| on_before(&trace, n) && !whose[n]);
                    json!({"part": "output", "news": both(news)})
                }
                "Changes" => json!({"part": "changes", "on": both(on)}),
                "Prompts" => json!({"part": "prompts"}),
                // The first of what the world does. All the others are in the same step.
                "MonstersRecover" => json!({"part": "over"}),
                _ => continue,
            };
            let action = if name == "MonstersRecover" {
                "World"
            } else {
                &name
            };
            trace.push(json!({"action": action, "state": state}));
        }
    }
    trace
}

/// Whether this player was there when the last line about it was written.
fn on_before(trace: &[Value], player: usize) -> bool {
    let name = ["p1", "p2"][player];
    let mut said = trace.iter().rev().map(|line| &line["state"]["on"][name]);
    said.find_map(Value::as_bool)
        .expect("it is in the first line")
}

/// Both loops go through a pulse as in the model, for a client that stops and reads again in time,
/// and for one that is given up.
#[test]
fn pulses_conform() {
    for (stops, again) in [(vec![1, 7, 130], vec![4, 126]), (vec![], vec![])] {
        let recorded = recording(&mut Cpp::new(program()), 260, &stops, &again);
        assert_eq!(not_in_the_model("pulse/Pulse", &[], &recorded), None);
        let rust = recording(&mut Rust::new(Mistake::None), 260, &stops, &again);
        assert_eq!(rust, recorded);
        let last = on_before(&recorded, 0);
        assert_eq!(
            last,
            stops.is_empty(),
            "whether the first player is still there"
        );
    }
}

/// The model refuses each of these at the first step that is wrong.
#[test]
fn wrong_pulses_are_rejected() {
    let recorded = recording(&mut Cpp::new(program()), 130, &[3], &[]);
    let place = |what: &dyn Fn(&Value) -> bool| recorded.iter().position(what).unwrap();
    // The first pulse with a client that is behind, and the last one.
    let behind = place(&|line| line["action"] == "StopsReading") + 1;
    let closes = place(&|line| line["state"]["on"]["p1"] == false);
    let refused = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut wrong = recorded.clone();
        change(&mut wrong);
        let line = not_in_the_model("pulse/Pulse", &[], &wrong);
        line.expect("a wrong pulse") - 1
    };
    let turns = |p1: bool, p2: bool| {
        move |wrong: &mut Vec<Value>| {
            wrong[behind]["state"]["turn"] = json!({"p1": p1, "p2": p2});
        }
    };
    assert_eq!(refused(&turns(true, true)), behind, "who sees nothing acts");
    assert_eq!(refused(&turns(false, false)), behind, "the other one waits");
    let world_first = |wrong: &mut Vec<Value>| wrong.swap(behind + 3, behind + 4);
    assert_eq!(
        refused(&world_first),
        behind + 3,
        "fights before the prompt"
    );
    let goes_on = |pulse: usize, on: bool| {
        move |wrong: &mut Vec<Value>| wrong[pulse]["state"]["on"]["p1"] = json!(on)
    };
    assert_eq!(refused(&goes_on(closes - 5, false)), closes - 5, "too soon");
    assert_eq!(refused(&goes_on(closes, true)), closes, "too late");
}
