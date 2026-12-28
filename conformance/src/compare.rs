//! Runs one history, the same players typing the same lines at the same pulses, on two builds
//! of the server, each in a fresh world, and says where they first differ.
//!
//! Each run gives a [`Record`]: all that was observed, in the order of time, and within a pulse
//! in the order of cause: the random numbers drawn, then what the players received, then the
//! saves. [`findings`] walks two records side by side. What to observe follows from the history
//! alone, so an observation that a record does not have is missing, and is reported as such; it
//! is not taken for "nothing happened".
//!
//! Nothing is normalized. Time, random numbers and what a pulse sees of the network come from
//! `lockstep.rs`, so all that is observed must be equal, times in saves too.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Write};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};

use game::random::generators::Given;

use crate::compile::{self, Build};
use crate::corpse::COPY;
use crate::lockstep::{
    Calls, Draw, Fault, Held, Outside, PULSES_PER_SECOND, Place, Report, Seen, places,
};
use crate::playable::PASSWORD;
use crate::save::Save;
use crate::server::{self, World};

/// The Unix time at which histories start, plus the seed: 15 June 2025.
pub const START: u64 = 1_750_000_000;
/// Ends the name of each step in which somebody logs in.
const ANSWERS: &str = "answers";
/// The time between the end of a server and the start of the next, in seconds.
const DOWN: u64 = 60;

pub struct Player {
    pub name: String,
    /// None for somebody new, who has none before they are made.
    pub save: Option<Save>,
    /// Whether their client takes GMCP.
    pub gmcp: bool,
    /// Whether a god deletes them. A save that is gone is a fault for everybody else.
    pub is_deleted: bool,
}

pub enum Act {
    /// Seconds since the previous server stopped, or zero at the first start.
    Start(u64),
    Connect(String),
    /// The connection that they made last is gone.
    HangUp(String),
    /// So is the one before it, from which they have taken their body over.
    HangUpOlder(String),
    /// Each line is typed by the player named: the first line of each player at once, and the
    /// next one a pulse later, as the server takes one line of each player in a pulse.
    Type(Vec<(String, String)>),
    Stop,
    /// These lines are typed, and the server ends by itself behind that pulse.
    End(Vec<(String, String)>),
    Crash,
}

pub struct Step {
    pub name: String,
    pub act: Act,
    /// How many pulses the server does.
    pub pulses: usize,
}

impl Step {
    fn elapsed(&self) -> usize {
        match self.act {
            Act::Stop | Act::End(_) | Act::Crash => 1,
            _ => self.pulses,
        }
    }

    /// The lines typed before this pulse of the step, counted from 0: line N of each player.
    fn typed_at(&self, pulse: usize) -> Vec<(&String, &String)> {
        let lines = match &self.act {
            Act::Type(lines) => lines,
            Act::End(lines) if pulse == 0 => {
                return lines.iter().map(|(who, line)| (who, line)).collect();
            }
            _ => return Vec::new(),
        };
        let mut before = HashMap::new();
        lines
            .iter()
            .filter_map(|(who, line)| {
                let n: &mut usize = before.entry(who).or_default();
                *n += 1;
                (*n == pulse + 1).then_some((who, line))
            })
            .collect()
    }
}

fn first_pulse_after<'a>(steps: impl IntoIterator<Item = &'a Step>) -> u64 {
    let pulses = steps.into_iter().map(|step| step.elapsed() as u64);
    pulses.sum::<u64>() + 1
}

/// What happens, on either server.
pub struct History {
    pub name: &'static str,
    pub seed: u64,
    /// Makes a fresh world with this name.
    pub world: fn(&str) -> World,
    pub players: Vec<Player>,
    pub steps: Vec<Step>,
    first_name_trial: Option<String>,
    count_saves: bool,
}

impl History {
    pub fn new(name: &'static str, seed: u64, world: fn(&str) -> World) -> History {
        History {
            name,
            seed,
            world,
            players: Vec::new(),
            steps: Vec::new(),
            first_name_trial: None,
            count_saves: false,
        }
        .then("the server starts", Act::Start(0), 0)
    }

    /// The optional `-p` startup on this history alone.
    pub fn counting_saves(mut self) -> History {
        self.count_saves = true;
        self
    }

    /// Someone who last played an hour before.
    pub fn player(mut self, name: &str, mut save: Save, gmcp: bool) -> History {
        save.logon = (START + self.seed) as i32 - 3600;
        save.birth = save.logon - 25_000_000;
        self.players.push(Player {
            name: name.to_owned(),
            save: Some(crate::playable::named(save, name)),
            gmcp,
            is_deleted: false,
        });
        self
    }

    /// A god deletes them in the course of it.
    pub fn deletes(mut self, who: &str) -> History {
        let theirs = self.players.iter_mut().find(|player| player.name == who);
        theirs.expect("a player").is_deleted = true;
        self
    }

    /// Somebody who has never played. [`History::makes`] is how they begin.
    pub fn newcomer(mut self, name: &str) -> History {
        self.players.push(Player {
            name: name.to_owned(),
            save: None,
            gmcp: false,
            is_deleted: false,
        });
        self
    }

    /// The first race, class and behaviour on offer, up to the menu.
    pub fn makes(self, who: &str) -> History {
        let lines = [who, "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", ""];
        self.connects(who, &lines)
    }

    /// Somebody connects and answers with these lines, which are not for the game.
    pub fn connects(self, who: &str, lines: &[&str]) -> History {
        let pulses = lines.len() + 4;
        let lines: Vec<_> = lines.iter().map(|line| (who, *line)).collect();
        self.then(&format!("{who} connects"), Act::Connect(who.to_owned()), 2)
            .step(&format!("{who} {ANSWERS}"), &lines, pulses)
    }

    pub fn hangs_up(self, who: &str, pulses: usize) -> History {
        let name = format!("{who} loses the link");
        self.then(&name, Act::HangUp(who.to_owned()), pulses)
    }

    pub fn older_hangs_up(self, who: &str, pulses: usize) -> History {
        let name = format!("{who} loses the older link");
        self.then(&name, Act::HangUpOlder(who.to_owned()), pulses)
    }

    fn then(mut self, name: &str, act: Act, pulses: usize) -> History {
        self.steps.push(Step {
            name: name.to_owned(),
            act,
            pulses,
        });
        self
    }

    /// The players named type these lines, during so many pulses.
    pub fn step(self, name: &str, typed: &[(&str, &str)], pulses: usize) -> History {
        for (who, _) in typed {
            let lines = typed.iter().filter(|(w, _)| w == who).count();
            assert!(
                lines <= pulses,
                "{name}: no time for {lines} lines of {who}"
            );
        }
        let typed = typed
            .iter()
            .map(|(who, line)| (who.to_string(), line.to_string()))
            .collect();
        self.then(name, Act::Type(typed), pulses)
    }

    pub fn log_in(self, who: &str) -> History {
        self.connects(who, &[who, PASSWORD, "", "1"])
    }

    /// Commands include the last pulse, even when the game stops itself.
    /// Leave out answers at login and in the editor.
    pub fn commands(&self) -> impl Iterator<Item = &str> {
        let typed = self.steps.iter().filter_map(|step| match &step.act {
            Act::Type(lines) if !step.name.ends_with(ANSWERS) => Some(lines),
            Act::End(lines) => Some(lines),
            _ => None,
        });
        typed.flatten().map(|(_, line)| line.as_str())
    }

    /// First new command that the reference should see in this telling.
    pub fn first_name_trial(&self) -> Option<&str> {
        self.first_name_trial.as_deref()
    }

    /// Try a different name first, keeping the original command and its time to act.
    pub fn trying_names(
        mut self,
        name: &'static str,
        other: impl Fn(&str) -> Option<String>,
    ) -> History {
        self.name = name;
        let played = self.steps.iter_mut();
        for step in played.filter(|step| !step.name.ends_with(ANSWERS)) {
            let Act::Type(lines) = &mut step.act else {
                continue;
            };
            let before = lines.len();
            let both = std::mem::take(lines).into_iter().flat_map(|(who, line)| {
                let first = other(&line).map(|other| {
                    self.first_name_trial.get_or_insert_with(|| other.clone());
                    (who.clone(), other)
                });
                first.into_iter().chain([(who, line)])
            });
            *lines = both.collect();
            step.pulses += lines.len() - before;
        }
        self
    }

    /// The server is asked to stop, saves everyone, and starts again.
    pub fn restart(self) -> History {
        self.restart_as("the server starts again")
    }

    /// Keep observations of successive starts separate in a single history.
    pub fn restart_as(self, name: &str) -> History {
        self.stop().then(name, Act::Start(DOWN), 0)
    }

    /// Something breaks in the server, and it saves everybody beside their last save.
    pub fn crash(self) -> History {
        self.then("the server crashes", Act::Crash, 0)
    }

    /// These lines have the server end by itself, or its time has come. It starts again.
    pub fn ends(self, name: &str, typed: &[(&str, &str)]) -> History {
        self.ends_after(name, typed, DOWN)
    }

    /// The same end, with this much time away before the next start.
    pub fn ends_after(self, name: &str, typed: &[(&str, &str)], seconds: u64) -> History {
        let typed = typed.iter();
        let typed = typed.map(|(who, line)| (who.to_string(), line.to_string()));
        self.then(name, Act::End(typed.collect()), 0).then(
            "the server starts again",
            Act::Start(seconds),
            0,
        )
    }

    pub fn stop(self) -> History {
        self.then("the server stops", Act::Stop, 0)
    }

    /// The pulse that comes behind all that is in it so far.
    pub fn next_pulse(&self) -> u64 {
        first_pulse_after(&self.steps)
    }

    /// The first pulse of the step with this name.
    pub fn pulse_of(&self, name: &str) -> u64 {
        let before = self.steps.iter().take_while(|step| step.name != name);
        first_pulse_after(before)
    }

    /// What was typed last when this was observed, each line with who typed it, and in which pulse.
    pub fn typed_before(&self, at: &At) -> Option<(u64, String)> {
        let steps = self.steps.iter().enumerate().take(at.step + 1).rev();
        let pulses = steps.flat_map(|(n, step)| {
            let first = first_pulse_after(&self.steps[..n]);
            let pulses = (0..step.elapsed()).rev();
            pulses.map(move |n| (first + n as u64, step.typed_at(n)))
        });
        let mut typed = pulses.filter(|(pulse, lines)| *pulse <= at.pulse && !lines.is_empty());
        typed.next().map(|(pulse, lines)| {
            let lines = lines.iter();
            let lines: Vec<_> = lines
                .map(|(who, line)| format!("{who} types {line:?}"))
                .collect();
            (pulse, lines.join(", "))
        })
    }
}

/// One of the two servers.
pub struct Side {
    pub build: Build,
    /// The one that starts after it, on what it left.
    pub then: Build,
    /// After one turn with the other server, the original starts again.
    back: bool,
    /// Its pulse is one of the history.
    pub fault: Option<Fault>,
}

impl Side {
    pub fn of(build: Build) -> Side {
        Side::changing(build, build)
    }

    pub fn changing(build: Build, then: Build) -> Side {
        Side {
            build,
            then,
            back: false,
            fault: None,
        }
    }

    pub fn changing_back(build: Build, then: Build) -> Side {
        Side {
            back: true,
            ..Side::changing(build, then)
        }
    }

    pub fn with(build: Build, fault: Fault) -> Side {
        Side {
            fault: Some(fault),
            ..Side::of(build)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Said(String),
    Draws(Vec<Drawn>),
    Text(Vec<u8>),
    Gmcp(Vec<String>),
    Save(Box<Save>),
    /// A hash of each file.
    Files(BTreeMap<String, u64>),
}

/// A random number, between which bounds it was wanted, and where it was drawn.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub given: Given,
    pub between: Option<(i32, i32)>,
    pub place: Arc<Place>,
}

/// The bits and the bounds together say which number came of it.
impl PartialEq for Drawn {
    fn eq(&self, other: &Drawn) -> bool {
        let bounds = self.between.zip(other.between);
        self.given == other.given
            && bounds.is_none_or(|(here, there)| here == there)
            && self.place.may_be(&other.place)
    }
}

impl fmt::Display for Drawn {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Place { function, line } = &*self.place;
        match self.given {
            Given::Bits(bits) => write!(f, "{bits}")?,
            Given::Number(number) => write!(f, "{number} of the second")?,
        }
        if let Some((from, to)) = self.between {
            write!(f, " for {from} to {to}")?;
        }
        write!(f, " in {function} ({line})")
    }
}

/// What was observed, of whom, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    pub step: usize,
    pub step_name: String,
    /// Pulses since the history began. The start of a server has the number of the pulse
    /// before it.
    pub pulse: u64,
    pub who: String,
    pub field: &'static str,
}

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "step {} ({}), pulse {}, {}, {}",
            self.step, self.step_name, self.pulse, self.who, self.field
        )
    }
}

/// The server, rather than a player.
pub const SERVER: &str = "the server";
pub const RUNNING: &str = "running";
pub const DRAWS: &str = "random numbers";
pub const SECOND: &str = "random numbers of xrand.c";
pub const TEXT: &str = "text";
pub const GMCP: &str = "GMCP";
pub const CONNECTION: &str = "connection";
pub const SAVE: &str = "save";
pub const FILES: &str = "files";

pub struct Record {
    /// What was run: which sources, program, world and input.
    pub bound: Vec<(&'static str, String)>,
    /// Err says why something could not be observed.
    pub observed: Vec<(At, Result<Value, String>)>,
    /// Who decided the positions, up to each time that a server stopped between two pulses. It
    /// is not compared, because two servers may differ in this. The tests look at it.
    pub calls: Vec<Calls>,
    pub seen: Seen,
    /// What each server has printed, one after the other, and then what is in the logs.
    pub log: String,
    /// Where the server ran, for whoever has the record to delete.
    pub world: World,
}

impl Record {
    /// What `who` read in a step, to check that a history did what it is there for.
    pub fn text_of(&self, who: &str, step: usize) -> String {
        let mut all = Vec::new();
        // Each player asks once per step. Only read the pulses of that step.
        let start = self.observed.partition_point(|(at, _)| at.step < step);
        for (at, value) in &self.observed[start..] {
            if at.step != step {
                break;
            }
            if let (true, Ok(Value::Text(text))) = (at.who == who, value) {
                all.extend(text);
            }
        }
        String::from_utf8_lossy(&all).into_owned()
    }

    /// Everything, in lines for people and for `diff`.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for (name, value) in &self.bound {
            writeln!(out, "{name}: {value}").unwrap();
        }
        for (at, value) in &self.observed {
            match value {
                Err(why) => writeln!(out, "{at}: missing, {why}").unwrap(),
                Ok(Value::Text(text)) => {
                    for line in String::from_utf8_lossy(text).split_inclusive('\n') {
                        writeln!(out, "{at}: {line:?}").unwrap();
                    }
                }
                Ok(Value::Draws(draws)) => {
                    for draw in draws {
                        writeln!(out, "{at}: {draw}").unwrap();
                    }
                }
                Ok(Value::Files(files)) => {
                    for (name, hash) in files {
                        writeln!(out, "{at}: {hash:016x} {name}").unwrap();
                    }
                }
                Ok(value) => writeln!(out, "{at}: {value:?}").unwrap(),
            }
        }
        out
    }
}

/// Runs a history on one server and writes down everything before anybody compares it.
struct Recorder<'h> {
    history: &'h History,
    /// Who has a connection to the server that runs, in the order in which they connected.
    connected: Vec<String>,
    step: usize,
    pulse: u64,
    observed: Vec<(At, Result<Value, String>)>,
    /// The server that runs.
    build: Build,
    /// The numbers drawn, by their place in `observed`, and in which server: their functions are
    /// looked up at the end.
    draws: Vec<(usize, Build, Vec<Draw>)>,
    calls: Vec<Calls>,
    seen: Seen,
}

impl Recorder<'_> {
    fn see(&mut self, who: &str, field: &'static str, value: Result<Value, String>) {
        let at = At {
            step: self.step,
            step_name: self.history.steps[self.step].name.clone(),
            pulse: self.pulse,
            who: who.to_owned(),
            field,
        };
        self.observed.push((at, value));
    }

    /// The connection that they made last.
    fn last_of(&self, who: &str) -> usize {
        let theirs = self.connected.iter().rposition(|one| one == who);
        theirs.expect("they have connected")
    }

    /// False when the server has ended.
    fn report(&mut self, report: Report) -> bool {
        let running = report.ended.is_none();
        let how = report.ended.unwrap_or_else(|| "yes".to_owned());
        self.see(SERVER, RUNNING, Ok(Value::Said(how)));
        self.draws
            .push((self.observed.len(), self.build, report.draws));
        self.calls.push(report.calls);
        self.seen.called.extend(report.seen.called);
        self.seen.missing.extend(report.seen.missing);
        self.see(SERVER, DRAWS, Ok(Value::Draws(Vec::new())));
        self.see(SERVER, SECOND, report.second.map(Value::Said));
        for (who, heard) in self.connected.clone().iter().zip(report.heard) {
            let (text, gmcp, connection) = match heard {
                Ok(heard) => (
                    Ok(Value::Text(heard.text)),
                    Ok(Value::Gmcp(heard.gmcp)),
                    Ok(Value::Said(format!(
                        "{}, typing {}",
                        if heard.closed { "closed" } else { "open" },
                        if heard.hidden { "hidden" } else { "shown" }
                    ))),
                ),
                Err(why) => (Err(why.clone()), Err(why.clone()), Err(why)),
            };
            self.see(who, TEXT, text);
            if let Ok(Value::Gmcp(messages)) = &gmcp
                && !messages.is_empty()
            {
                let players = &self.history.players;
                let takes = players.iter().any(|p| p.gmcp && &p.name == who);
                assert!(takes, "{who} refused GMCP");
            }
            self.see(who, GMCP, gmcp);
            self.see(who, CONNECTION, connection);
        }
        running
    }

    fn read_saves(&mut self, world: &World) {
        for player in &self.history.players {
            let save = match fs::read(world.save_path(&player.name)) {
                Ok(bytes) => Save::decode(&bytes).map(|save| Value::Save(Box::new(save))),
                Err(e) if e.kind() == ErrorKind::NotFound && player.save.is_none() => {
                    Ok(Value::Said("none yet".to_owned()))
                }
                Err(e) if e.kind() == ErrorKind::NotFound && player.is_deleted => {
                    Ok(Value::Said("deleted".to_owned()))
                }
                Err(e) => Err(e.to_string()),
            };
            self.see(&player.name, SAVE, save);
        }
        // It goes as soon as somebody takes something out of the corpse, and nobody reads of that.
        let copy = world.lib().join(COPY);
        let copy = if copy.exists() { "a copy" } else { "none" };
        self.see(SERVER, COPY, Ok(Value::Said(copy.to_owned())));
    }
}

/// Run `history` on one server, in a world of its own.
pub fn record(history: &History, side: &Side) -> Record {
    with_pages(history, side, |_| None)
}

/// The same history. A client that accepts GMCP can play through the page as well.
pub fn with_pages(
    history: &History,
    side: &Side,
    mut page_for: impl FnMut(&str) -> Option<Box<dyn server::Page>>,
) -> Record {
    let world = (history.world)(history.name);
    for player in &history.players {
        if let Some(save) = &player.save {
            fs::write(world.save_path(&player.name), save.encode()).unwrap();
        }
    }
    let bound = bound(history, side, &world);
    let mut r = Recorder {
        history,
        connected: Vec::new(),
        step: 0,
        pulse: 0,
        observed: Vec::new(),
        build: side.build,
        draws: Vec::new(),
        calls: Vec::new(),
        seen: Seen::default(),
    };
    let mut outside = Outside {
        time: START + history.seed,
        seed: history.seed as u32,
    };
    let mut held: Option<Held> = None;
    let mut log = String::new();
    // The pulse before the first one of the server that runs.
    let mut started = 0;
    let mut next = side.then;
    for (n, step) in history.steps.iter().enumerate() {
        r.step = n;
        let mut running = true;
        match &step.act {
            Act::Start(seconds) => {
                outside.time += *seconds;
                // This server counts from 0. A fault of an earlier one is not made again.
                let fault = side.fault.clone().filter(|f| f.pulse > r.pulse);
                let fault = fault.map(|f| Fault {
                    pulse: f.pulse - r.pulse,
                    ..f
                });
                log += &world.output();
                let extra: &[&str] = if history.count_saves { &["-p"] } else { &[] };
                let (server, report) =
                    Held::with_options(&world, r.build, outside, fault.as_ref(), extra);
                held = Some(server);
                r.connected.clear();
                started = r.pulse;
                running = r.report(report);
            }
            Act::Connect(who) => {
                let player = history.players.iter().find(|p| p.name == *who).unwrap();
                let server = held.as_mut().unwrap();
                let page = if player.gmcp { page_for(who) } else { None };
                server.with_page(player.gmcp, page);
                r.connected.push(who.clone());
            }
            Act::HangUp(who) | Act::HangUpOlder(who) => {
                let connections = r.connected.iter().enumerate().rev();
                let mut theirs = connections.filter(|(_, one)| *one == who);
                let place = usize::from(matches!(step.act, Act::HangUpOlder(_)));
                let (connection, _) = theirs.nth(place).expect("they have such a connection");
                held.as_mut().unwrap().hang_up(connection);
            }
            Act::Type(_) => {}
            Act::Stop | Act::End(_) | Act::Crash => {
                r.pulse += 1;
                let mut held = held.take().unwrap();
                let report = match &step.act {
                    Act::Crash => held.crash(),
                    Act::End(_) => {
                        for (who, line) in step.typed_at(0) {
                            held.send(r.last_of(who), line);
                        }
                        held.pulse()
                    }
                    _ => held.stop(),
                };
                r.report(report);
                outside.time += (r.pulse - started) / PULSES_PER_SECOND;
                outside.seed = outside.seed.wrapping_add(1);
                r.build = next;
                if side.back {
                    next = side.build;
                }
            }
        }
        for n in 0..step.pulses {
            if running {
                let held = held.as_mut().unwrap();
                for (who, line) in step.typed_at(n) {
                    held.send(r.last_of(who), line);
                }
                r.pulse += 1;
                running = r.report(held.pulse());
            }
        }
        if !running {
            // Also when both servers end here, as nobody has seen the rest of the history.
            r.pulse += 1;
            r.see(SERVER, RUNNING, Err("the server had ended".to_owned()));
            break;
        }
        r.read_saves(&world);
        if matches!(step.act, Act::Stop | Act::End(_) | Act::Crash) {
            r.see(SERVER, FILES, Ok(Value::Files(files(&world.lib()))));
        }
    }
    drop(held);
    for build in BTreeSet::from([side.build, side.then]) {
        name_places(build, &mut r);
    }
    // text_of relies on the recorder appending each step after the last.
    assert!(r.observed.iter().map(|(at, _)| at.step).is_sorted());
    Record {
        bound,
        observed: r.observed,
        calls: r.calls,
        seen: r.seen,
        log: log + &world.log(),
        world,
    }
}

fn name_places(build: Build, r: &mut Recorder) {
    let here = || r.draws.iter().filter(|(_, b, _)| *b == build);
    let all: Vec<&Draw> = here().flat_map(|(_, _, draws)| draws).collect();
    let places = places(build, &all);
    for (at, _, draws) in here() {
        let drawn = draws.iter().map(|draw| Drawn {
            given: draw.given,
            between: draw.between,
            place: draw.place(&places),
        });
        r.observed[*at].1 = Ok(Value::Draws(drawn.collect()));
    }
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A hash of each file. Most are as they were in the template, and those are hashed once in a test process.
fn files(dir: &Path) -> BTreeMap<String, u64> {
    type Known = BTreeMap<String, (Vec<u8>, u64)>;
    static KNOWN: OnceLock<Known> = OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let with_hash = |bytes: Vec<u8>| {
            let hash = hash(&bytes);
            (bytes, hash)
        };
        let all = contents(server::client_template()).into_iter();
        all.map(|(name, bytes)| (name, with_hash(bytes))).collect()
    });
    let one = |(name, bytes): (String, Vec<u8>)| {
        let hash = match known.get(&name) {
            Some((same, hash)) if *same == bytes => *hash,
            _ => hash(bytes),
        };
        (name, hash)
    };
    let mut all = contents(dir);
    // These are in the throwaway world, alongside lib. The rest of the server log has
    // dates and diagnostics of its own.
    for name in [
        "../logs/actions/skills.log",
        "../logs/actions/spells.log",
        "../logs/pkill/death.log",
        "../logs/help_request/unknown_topic.log",
    ] {
        match fs::read(dir.join(name)) {
            Ok(bytes) => {
                all.insert(name.to_owned(), bytes);
            }
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => (),
            Err(why) => panic!("cannot read {name}: {why}"),
        }
    }
    all.into_iter().map(one).collect()
}

fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(top: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(top, &path, out);
            // Whether the disk has room, which the C++ server asks before it saves in a crash.
            } else if !path.ends_with("CheckSpace.junk") {
                let name = path.strip_prefix(top).unwrap().display().to_string();
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// What a record is about.
fn bound(history: &History, side: &Side, world: &World) -> Vec<(&'static str, String)> {
    let run = |program: &str, args: &[&str]| {
        let mut command = Command::new(program);
        command.args(args).current_dir(crate::repo());
        let output = command.output().unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    let program = |build| {
        let binary = compile::server(build);
        let digest = crate::evidence::rehearsal::digest(&binary).expect("a server digest");
        let sha = digest.strip_prefix("sha256:").unwrap();
        format!("{}, sha256 {sha}", binary.display())
    };
    let players: Vec<_> = history
        .players
        .iter()
        .map(|p| {
            (
                &p.name,
                p.gmcp,
                p.save.as_ref().map(|save| hash(save.encode())),
            )
        })
        .collect();
    let steps: String = history
        .steps
        .iter()
        .map(|step| match &step.act {
            Act::Type(lines) => format!("\n  {}: {lines:?}, {} pulses", step.name, step.pulses),
            _ => format!("\n  {}: {} pulses", step.name, step.pulses),
        })
        .collect();
    vec![
        ("commit", run("git", &["rev-parse", "HEAD"])),
        ("changed since", run("git", &["status", "--short"])),
        // Its directory has a hash of the sources, the patches in order and the flags.
        ("server", program(side.build)),
        ("server after a restart", program(side.then)),
        ("then the original again", side.back.to_string()),
        (
            "compiler",
            run("g++", &["--version"])
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned(),
        ),
        ("world", format!("{:016x}", hash(files(&world.lib())))),
        ("history", history.name.to_owned()),
        ("seed", history.seed.to_string()),
        ("starts at", (START + history.seed).to_string()),
        ("fault", format!("{:?}", side.fault)),
        (
            "players: name, GMCP, hash of the save",
            format!("{players:?}"),
        ),
        ("steps", steps),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    Differs {
        at: At,
        /// Which part of the field differs first: a line, a message or a value.
        part: String,
        /// That part, on either side.
        reference: String,
        candidate: String,
    },
    /// Something was not observed, so nobody can say that the two are the same.
    Incomplete {
        at: At,
        side: &'static str,
        why: String,
    },
}

impl Finding {
    pub fn at(&self) -> &At {
        match self {
            Finding::Differs { at, .. } | Finding::Incomplete { at, .. } => at,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Finding::Differs {
                at,
                part,
                reference,
                candidate,
            } => write!(
                f,
                "{at}, {part}\n  reference: {reference}\n  candidate: {candidate}"
            ),
            Finding::Incomplete { at, side, why } => {
                write!(f, "incomplete evidence: {at}, {side}: {why}")
            }
        }
    }
}

const NOTHING: &str = "(nothing)";
const REFERENCE: &str = "the reference";
const CANDIDATE: &str = "the candidate";
/// After one more random number, hundreds of thousands of things may differ.
const MOST: usize = 1000;

/// The places where two lists differ, with what each has there.
fn places_of<T: PartialEq>(
    what: &str,
    a: &[T],
    b: &[T],
    show: impl Fn(&T) -> String,
) -> Vec<(String, String, String)> {
    let side = |item: Option<&T>| item.map_or(NOTHING.to_owned(), &show);
    (0..a.len().max(b.len()))
        .map(|i| (i, a.get(i), b.get(i)))
        .filter(|(_, a, b)| a != b)
        .take(MOST)
        .map(|(i, a, b)| (format!("{what} {}", i + 1), side(a), side(b)))
        .collect()
}

/// The parts that differ, each with what the two sides have there.
fn parts(a: &Value, b: &Value) -> Vec<(String, String, String)> {
    match (a, b) {
        (Value::Draws(a), Value::Draws(b)) => places_of("number", a, b, Drawn::to_string),
        (Value::Text(a), Value::Text(b)) => {
            let lines = |text: &[u8]| -> Vec<Vec<u8>> {
                let lines = text.split_inclusive(|c| *c == b'\n');
                lines.map(<[u8]>::to_vec).collect()
            };
            places_of("line", &lines(a), &lines(b), |line| {
                format!("{:?}", String::from_utf8_lossy(line))
            })
        }
        (Value::Gmcp(a), Value::Gmcp(b)) => places_of("message", a, b, String::clone),
        (Value::Files(a), Value::Files(b)) => {
            let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            let side = |files: &BTreeMap<String, u64>, name: &String| {
                let hash = files.get(name).map(|hash| format!("hash {hash:016x}"));
                hash.unwrap_or(NOTHING.to_owned())
            };
            names
                .into_iter()
                .filter(|n| a.get(*n) != b.get(*n))
                .map(|n| (n.clone(), side(a, n), side(b, n)))
                .collect()
        }
        (Value::Save(a), Value::Save(b)) => a
            .differences(b)
            .into_iter()
            .map(|(name, a, b)| (name, format!("{a:?}"), format!("{b:?}")))
            .collect(),
        (Value::Said(a), Value::Said(b)) if a == b => Vec::new(),
        (Value::Said(a), Value::Said(b)) => vec![("all of it".to_owned(), a.clone(), b.clone())],
        // Such as a save, and nobody who has one yet.
        (a, b) => {
            let side = |value: &Value| match value {
                Value::Said(what) => what.clone(),
                _ => "there is one".to_owned(),
            };
            vec![("all of it".to_owned(), side(a), side(b))]
        }
    }
}

/// Everything that differs or is missing, the first one first, up to [`MOST`].
pub fn findings(reference: &Record, candidate: &Record) -> Vec<Finding> {
    let mut found = Vec::new();
    let missing = |at: &At, side, why: &str| Finding::Incomplete {
        at: at.clone(),
        side,
        why: why.to_owned(),
    };
    let (mut a, mut b) = (reference.observed.iter(), candidate.observed.iter());
    while found.len() < MOST {
        let (at, a, b) = match (a.next(), b.next()) {
            (None, None) => break,
            (Some((at, a)), Some((there, b))) if at == there => (at, a, b),
            // The history is the same, so one of the two lacks what the other has next. What
            // comes after it cannot be paired.
            (Some((at, _)), Some((there, _))) if b.any(|(later, _)| later == at) => {
                found.push(missing(there, REFERENCE, "never observed"));
                break;
            }
            (Some((at, _)), _) => {
                found.push(missing(at, CANDIDATE, "never observed"));
                break;
            }
            (None, Some((at, _))) => {
                found.push(missing(at, REFERENCE, "never observed"));
                break;
            }
        };
        match (a, b) {
            (Ok(a), Ok(b)) => {
                let differs = |(part, reference, candidate)| Finding::Differs {
                    at: at.clone(),
                    part,
                    reference,
                    candidate,
                };
                found.extend(parts(a, b).into_iter().map(differs));
            }
            (Err(why), _) => found.push(missing(at, REFERENCE, why)),
            (_, Err(why)) => found.push(missing(at, CANDIDATE, why)),
        }
    }
    found.truncate(MOST);
    found
}

/// A difference that somebody has looked at and wants. It covers one finding of one history
/// with one seed, and only while the finding reads exactly like this: with these pulses, this
/// old observation and this new one.
pub struct Reviewed<'a> {
    pub history: &'a str,
    pub seed: u64,
    /// As [`Finding`] is printed.
    pub finding: &'a str,
    pub why: &'a str,
}

/// What nobody has reviewed: findings that `reviewed` does not have, and what it has that is no
/// longer found.
pub fn unexplained(history: &History, found: &[Finding], reviewed: &[Reviewed]) -> Vec<String> {
    let mut wanted: Vec<&Reviewed> = reviewed
        .iter()
        .filter(|r| r.history == history.name && r.seed == history.seed)
        .collect();
    let mut left = Vec::new();
    for finding in found.iter().map(Finding::to_string) {
        match wanted.iter().position(|r| r.finding == finding) {
            Some(i) => drop(wanted.remove(i)),
            None => left.push(finding),
        }
    }
    let gone = wanted
        .iter()
        .map(|r| format!("reviewed, but no longer found ({}):\n{}", r.why, r.finding));
    left.extend(gone);
    left
}

/// Run `history` on both servers, side by side, and only then compare them. On a difference
/// the worlds stay, each with its record.
pub fn compare(
    history: &History,
    reference: &Side,
    candidate: &Side,
    reviewed: &[Reviewed],
) -> Result<[Record; 2], String> {
    let records = std::thread::scope(|scope| {
        let reference = scope.spawn(|| record(history, reference));
        let candidate = record(history, candidate);
        [reference.join().expect("the reference failed"), candidate]
    });
    judge(history, &records[0], &records[1], reviewed)?;
    Ok(records)
}

/// The second half of [`compare`], for records that are there already.
pub fn judge(
    history: &History,
    a: &Record,
    b: &Record,
    reviewed: &[Reviewed],
) -> Result<(), String> {
    let left = unexplained(history, &findings(a, b), reviewed);
    if left.is_empty() {
        return Ok(());
    }
    let mut text = format!(
        "{} with seed {}: {} differences, the first ones:\n",
        history.name,
        history.seed,
        left.len()
    );
    for finding in left.iter().take(3) {
        writeln!(text, "{finding}").unwrap();
    }
    for (side, record) in [(REFERENCE, a), (CANDIDATE, b)] {
        let file = record.world.root.join("record");
        fs::write(&file, record.dump()).unwrap();
        writeln!(text, "{side}: {}", file.display()).unwrap();
    }
    Err(text)
}
