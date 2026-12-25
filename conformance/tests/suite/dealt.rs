//! Stories that nobody has written. Four people type the lines of [`stories`](crate::stories) in any
//! order, with other names, things and words in them. They also lose their links, come back and wait. So
//! each command meets all others.
//!
//! What differs between the servers is a failure, with the shortest story that shows it: Ephyra leaves out
//! what it does not need. It also says how to tell the same one again.

#![cfg(target_os = "linux")]

use std::ops::ControlFlow;
use std::sync::Mutex;

use conformance::compare::History;
use conformance::known::{Known, change};
use ephyra::config::ShrinkConfig;
use ephyra::{Config, GenExt, Source, TestResult};
use game::commands::{Command, Handler};

use crate::knowing::{things_go_as_in_the_model, with_things_in_two_places};
use crate::stories::{
    ANN, AT_THE_BANK, AT_THE_BOARD, AT_THE_GROCER, BANK, BOB, CID, COMMANDS, Different, GOD, GONE,
    GROCER, GUARDS, NONE, PARK, Told, city, most_of_one, parts, people, tell,
};

const ALL: [&str; 4] = [ANN, BOB, CID, GOD];

/// What is typed besides the lines of the stories: ways, so that they get about, and what a menu takes,
/// for whoever has quit.
const MORE: &[&str] = &[
    "{way:}",
    "{way:}",
    "{way:}",
    "{way:}",
    "{way:}",
    "{way:}",
    "{way:}",
    "{way:}",
    "scan {way:}",
    "look {thing:}",
    "look in {thing:}",
    "group all",
    "shadow {who:}",
    "1",
    "1",
    "1",
    "",
];

/// What can stand in braces.
fn some(g: &mut Source, kind: &str) -> String {
    const WHO: &[&str] = &[
        "propann", "propbob", "propcid", "propgod", "ann", "bob", "dummy", "dummy", "2.dummy",
        "me", "self", "someone", "all", "",
    ];
    const THINGS: &[&str] = &["key", "key", "torch", "all", "2.key", "bread", "door", ""];
    const DOORS: &[&str] = &[
        "door",
        "door",
        "door east",
        "door west",
        "east",
        "west",
        "key",
        "",
    ];
    const WAYS: &[&str] = &["north", "east", "south", "west", "up", "down"];
    const WORDS: &[&str] = &[
        "hello",
        "hello there, friend",
        "look",
        "say",
        "warrior",
        "door",
        "$n and $N",
        "100%s",
        "&r red",
        "~",
        "a-b",
        "$$",
        "",
    ];
    const NUMBERS: &[&str] = &["1", "10", "0", "-5", "1000", "30", "2147483648", "x", ""];
    let words = match kind {
        "who" => WHO,
        "thing" => THINGS,
        "door" => DOORS,
        "way" => WAYS,
        "words" => WORDS,
        "number" => NUMBERS,
        "social" => return one_of(g, Handler::Action).to_owned(),
        "channel" => return one_of(g, Handler::Comm).to_owned(),
        "line" => {
            let line = *g.pick(&lines());
            // An order to order would go on for ever.
            let is_order = line.contains("{line:");
            return if is_order {
                String::new()
            } else {
                fill(g, line)
            };
        }
        _ => panic!("what is {kind}?"),
    };
    (*g.pick(words)).to_owned()
}

/// The name of a command that does this.
fn one_of(g: &mut Source, handler: Handler) -> &'static str {
    let all: Vec<_> = Command::all()
        .filter(|one| one.handler() == handler)
        .collect();
    g.pick(&all).name()
}

fn fill(g: &mut Source, line: &str) -> String {
    let parts = parts(line).map(|(text, braces)| match braces {
        Some((kind, _)) => [text, &some(g, kind)].concat(),
        None => text.to_owned(),
    });
    parts.collect()
}

fn lines() -> Vec<&'static str> {
    let steps = COMMANDS.iter().map(|(_, lines)| *lines);
    let told = steps
        .chain([AT_THE_BANK, AT_THE_BOARD, AT_THE_GROCER])
        .flatten();
    let told = told.map(|(_, line)| *line);
    told.chain(MORE.iter().copied()).collect()
}

/// What happens next in a story.
#[derive(Clone, Debug)]
enum Event {
    Types(&'static str, String),
    /// The connection breaks, and they come back a while later.
    LosesTheLink(&'static str),
    /// They log in while they are in the game, and only then the older connection ends.
    TakesOver(&'static str),
    TimePasses(usize),
}

#[derive(Clone, Debug)]
struct Story {
    seed: u64,
    /// Where they have slept.
    rooms: [i32; 4],
    events: Vec<Event>,
}

/// Somebody who can type this, most of the time.
fn typist(g: &mut Source, line: &str) -> &'static str {
    let word = line.split(' ').next().unwrap_or_default();
    let command = Command::find(word.as_bytes());
    let is_for_gods = command.is_some_and(|command| command.needs().group.is_some());
    match is_for_gods && g.bool_with(0.9) {
        true => GOD,
        false => g.pick(&ALL),
    }
}

/// All lines in any order, and now and then something that nobody types.
fn any(g: &mut Source) -> Story {
    let mut lines = lines();
    let mut events = Vec::new();
    while !lines.is_empty() {
        let line = lines.swap_remove(g.index(lines.len()));
        let line = fill(g, line);
        events.push(Event::Types(typist(g, &line), line));
        if g.int(0..20) == 0 {
            let who = *g.pick(&ALL);
            events.push(match g.int(0..3) {
                0 => Event::LosesTheLink(who),
                1 => Event::TakesOver(who),
                _ => Event::TimePasses(g.int(1..=120)),
            });
        }
    }
    Story {
        seed: g.int(0..1_000_000u64),
        rooms: [(); 4].map(|()| *g.pick(&[GUARDS, PARK, BANK, GROCER, GONE, NONE])),
        events,
    }
}

/// Without some of the events, those at the end first: they come after the difference.
fn shorter(story: &Story, visitor: &mut dyn FnMut(Story) -> ControlFlow<()>) -> ControlFlow<()> {
    let events = &story.events;
    let mut part = events.len();
    while part > 0 {
        for end in (part..=events.len()).rev().step_by(part) {
            let events = [&events[..end - part], &events[end..]].concat();
            visitor(Story {
                events,
                ..story.clone()
            })?;
        }
        part /= 2;
    }
    ControlFlow::Continue(())
}

/// All four log in, and then this happens.
fn history(story: &Story) -> History {
    /// So many lines at most before the saves are compared.
    const STEP: usize = 12;
    let told = History::new("dealt", story.seed, city).that_says_what_it_knows();
    let mut told = people(told, story.rooms);
    for who in ALL {
        told = told.log_in(who);
    }
    let is_typed = |event: &Event| matches!(event, Event::Types(..));
    for part in story.events.chunk_by(|a, b| is_typed(a) && is_typed(b)) {
        for step in part.chunks(STEP) {
            told = match &step[0] {
                Event::Types(..) => {
                    let lines = step.iter().filter_map(|event| match event {
                        Event::Types(who, line) => Some((*who, line.as_str())),
                        _ => None,
                    });
                    let lines: Vec<_> = lines.collect();
                    told.step("they type", &lines, most_of_one(&lines) + 1)
                }
                Event::LosesTheLink(who) => told.hangs_up(who, 5).log_in(who),
                Event::TakesOver(who) => told.log_in(who).older_hangs_up(who, 3),
                Event::TimePasses(pulses) => told.step("time passes", &[], *pulses),
            };
        }
    }
    told.stop()
}

/// Two servers that say the same can both be wrong.
fn both_are_right(told: Told) -> TestResult {
    if let Err(why) = things_go_as_in_the_model(&told.changes[0]) {
        return TestResult::Fail(why.to_string());
    }
    // The same mistake in both is no difference, and the model sees it.
    let wrong = told.changes.map(with_things_in_two_places);
    let [there, here] = [&wrong[0], &wrong[1]].map(|changes| {
        let mut known = Known::new();
        let lines = changes
            .iter()
            .map(|(_, changes)| change(&mut known, changes));
        lines.collect::<Vec<_>>()
    });
    assert_eq!(there, here);
    assert!(things_go_as_in_the_model(&wrong[0]).is_err());
    TestResult::Pass
}

/// Whatever the four do in whatever order, it is the same in both servers. And what these know goes the
/// way of the model, which also notices what is wrong in both.
#[test]
fn anything_does_the_same() {
    const SECOND: u64 = 1000;
    let config = Config {
        shrink: ShrinkConfig {
            timeout_ms: Some(300 * SECOND),
            ..ShrinkConfig::default()
        },
        ..Config::default().tests(4)
    };
    // The worlds of the last that failed, which is the shortest.
    let last = Mutex::new(None::<Different>);
    let report = ephyra::check(&config, any.with_shrink(shorter), |story| {
        let different = match tell(&history(&story)) {
            Ok(told) => return both_are_right(told),
            Err(different) => different,
        };
        let text = different.text.clone();
        let before = last.lock().unwrap().replace(different);
        if let Some(before) = before {
            before.delete();
        }
        TestResult::Fail(text)
    });
    report.assert_passed();
}
