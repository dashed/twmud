//! What the drivers of `spock test` were really asked, and how often each step comes up.
//!
//! spock says only whether a step was done at all, in any walk. If it is done in one of a hundred, a
//! change of the spec that makes other walks can lose it, and a mistake that shows only after it is
//! missed from then on. Nor does it say how a driver ended, or where a walk went wrong that was meant to.
//! So [`relay`] stands between spock and each driver, and writes everything down.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt::{self, Display};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};

use serde_json::{Value, json};

/// In `folder`, a program that stands for this driver: a link to `relay`, a program that only calls
/// [`relay`]. Beside it is written which driver it is.
pub fn stands_for(driver: &Path, relay: &Path, folder: &Path) -> PathBuf {
    let link = folder.join(driver.file_name().unwrap());
    symlink(relay, &link).unwrap();
    fs::write(beside(&link), driver.to_str().unwrap()).unwrap();
    link
}

fn beside(link: &Path) -> PathBuf {
    link.with_extension("driver")
}

enum Reply<'a> {
    Reset,
    Step { action: &'a str, taken: bool },
}

/// Only a reset can answer with the initial state alone. A driver that
/// cannot perform a step says nothing about whether the game would refuse it.
fn resolved<'a>(request: &'a Value, reply: &Value) -> Result<Reply<'a>, &'static str> {
    if reply.get("error").is_some() || !reply["state"].is_object() {
        return Err("invalid driver state");
    }
    let taken = match reply.get("outcome") {
        None if request["op"] == "reset" => true,
        None => return Err("missing driver outcome"),
        Some(outcome) if outcome == "took" => true,
        Some(outcome) if outcome == "refused" => false,
        Some(_) => return Err("unsupported driver outcome"),
    };
    match request["op"].as_str() {
        Some("reset") if taken => Ok(Reply::Reset),
        Some("step") => {
            let action = request["action"]
                .as_str()
                .filter(|s| !short(s).is_empty())
                .ok_or("missing driver action")?;
            Ok(Reply::Step { action, taken })
        }
        _ => Err("unexpected driver operation"),
    }
}

/// Hands each line of spock to the driver and each answer back. It writes a file of JSON lines: with
/// which arguments the driver began, for each walk which steps were done and the walk itself, as
/// `spock trace` reads it, and how the driver ended.
pub fn relay() -> ! {
    let mut words = std::env::args_os();
    let link = PathBuf::from(words.next().unwrap());
    let args: Vec<OsString> = words.collect();
    let driver = fs::read_to_string(beside(&link)).expect("which driver is it?");
    let file = link.with_file_name(format!("{}.walks", std::process::id()));
    let mut file = fs::File::create(file).unwrap();
    let mut write = |line: Value| writeln!(file, "{line}").unwrap();
    let mut child = Command::new(driver)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the driver");
    let (mut asks, answers) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let mut answers = BufReader::new(answers);
    write(json!({"args": args.join(" ".as_ref()).into_string().unwrap()}));
    let mut walk: Option<(BTreeSet<String>, Walk)> = None;
    let mut ends = |walk: Option<(BTreeSet<String>, Walk)>| {
        if let Some((steps, Walk { trace, refused })) = walk {
            write(json!({"steps": steps, "trace": trace, "refused": refused}));
        }
    };
    let mut invalid = None;
    let mut unfinished = None;
    let mut read = |line: &str| match crate::reported::value(line) {
        Ok(value) => Some(value),
        Err(why) => {
            invalid = Some(why);
            None
        }
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            unfinished = Some("unreadable request");
            break;
        };
        // Neither the driver nor spock must act on the last of two keys.
        let Some(request) = read(&line) else { break };
        let sent = writeln!(asks, "{line}");
        if request["op"] == "quit" {
            break;
        }
        if sent.is_err() {
            unfinished = Some("driver gone before request");
            break;
        }
        let mut answer = String::new();
        match answers.read_line(&mut answer) {
            Ok(0) => {
                unfinished = Some("no reply from driver");
                break;
            }
            Err(_) => {
                unfinished = Some("unreadable driver reply");
                break;
            }
            Ok(_) if !answer.ends_with('\n') => {
                unfinished = Some("unfinished driver reply");
                break;
            }
            Ok(_) => {}
        }
        let Some(reply) = read(&answer) else { break };
        let state = &reply["state"];
        match resolved(&request, &reply) {
            Ok(Reply::Reset) => {
                let begins = Walk {
                    trace: vec![json!({"state": state})],
                    refused: None,
                };
                ends(walk.replace((BTreeSet::new(), begins)));
            }
            Ok(Reply::Step { action, taken }) => {
                let Some((steps, walk)) = &mut walk else {
                    unfinished = Some("driver step before reset");
                    break;
                };
                walk.refused = (!taken).then(|| action.to_owned());
                if taken {
                    steps.insert(short(action).to_owned());
                    let line = json!({"action": action, "args": request["args"], "state": state});
                    walk.trace.push(line);
                }
            }
            Err(why) => {
                unfinished = Some(why);
                break;
            }
        }
        let mut output = std::io::stdout().lock();
        let sent = write!(output, "{answer}").and_then(|_| output.flush());
        if sent.is_err() {
            unfinished = Some("cannot deliver driver reply");
            break;
        }
    }
    ends(walk);
    drop(asks);
    // Close the request pipe first. A clean exit cannot stand in for
    // an answer or erase an unsolicited one at the end of the stream.
    if invalid.is_none() && unfinished.is_none() {
        match answers.fill_buf() {
            Ok([]) => {}
            Ok(_) => unfinished = Some("extra driver reply"),
            Err(_) => unfinished = Some("unreadable driver reply"),
        }
    }
    drop(answers);
    let invalid = invalid.or_else(|| unfinished.map(str::to_owned));
    let ended = child.wait().unwrap().code();
    if let Some(why) = invalid {
        write(json!({"ended": ended, "invalid": why}));
        eprintln!("invalid driver traffic: {why}");
        exit(101);
    }
    write(json!({"ended": ended}));
    exit(ended.unwrap_or(101));
}

/// A step in fewer than one of so many walks is thin.
const THIN: usize = 20;

/// In how many walks each step was done, by the arguments of the driver. Two tests with the same
/// arguments count as one.
#[derive(Debug, Default)]
pub struct Walks(BTreeMap<String, (usize, BTreeMap<String, usize>)>);

/// The files of the relays in `folder`, line by line: they are too long to have in memory at once.
fn files(folder: &Path) -> impl Iterator<Item = impl Iterator<Item = Result<Value, String>>> {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let files = files.filter(|file| file.extension().is_some_and(|kind| kind == "walks"));
    files.map(|file| {
        let lines = BufReader::new(fs::File::open(file).unwrap()).lines();
        lines.map(|line| crate::reported::value(&line.map_err(|why| why.to_string())?))
    })
}

/// A step is credited once per walk, however many times it was taken.
fn short(action: &str) -> &str {
    action.rsplit("::").next().unwrap()
}

fn names(line: &Value) -> Result<BTreeSet<&str>, &'static str> {
    let stated = line["steps"].as_array().ok_or("no steps in a walk")?;
    let trace = line["trace"].as_array().ok_or("no trace in a walk")?;
    let (begin, rest) = trace.split_first().ok_or("no reset in a walk")?;
    if begin.as_object().is_none_or(|o| o.len() != 1) || !begin["state"].is_object() {
        return Err("invalid reset in a walk");
    }
    let valid = |v: &Value| v.as_str().is_some_and(|s| !short(s).is_empty());
    let last = line.get("refused").ok_or("missing last outcome")?;
    if line.as_object().is_none_or(|o| o.len() != 3) || !(last.is_null() || valid(last)) {
        return Err("invalid walk record");
    }
    let mut taken = BTreeSet::new();
    for step in rest {
        if step.as_object().is_none_or(|o| o.len() != 3)
            || !step["state"].is_object()
            || !step
                .get("args")
                .is_some_and(|a| a.is_array() || a.is_null())
            || !valid(&step["action"])
        {
            return Err("invalid step in a walk");
        }
        taken.insert(short(step["action"].as_str().unwrap()));
    }
    // The writer uses an ordered set. The summary may neither pad nor omit a step.
    let actual = taken.iter().copied().map(Some);
    if stated.iter().map(Value::as_str).ne(actual) {
        return Err("walk steps disagree with trace");
    }
    Ok(taken)
}

impl Walks {
    /// Adds what the relays in `folder` have written. For a driver that did not end well, or never,
    /// it is an error.
    pub fn add(&mut self, folder: &Path) -> Result<(), String> {
        let mut wrong = Vec::new();
        for mut file in files(folder) {
            let first = file.next().transpose()?.unwrap_or_default();
            if first.as_object().is_some_and(|fields| fields.len() != 1) {
                return Err("unexpected fields beside driver arguments".into());
            }
            let args = first["args"].as_str().ok_or("a driver that never began")?;
            let (walks, steps) = self.0.entry(args.to_owned()).or_default();
            let mut ended = None;
            for line in file {
                let line = line?;
                if ended.is_some() {
                    return Err("another record after the driver ended".into());
                }
                if let Some(why) = line["invalid"].as_str() {
                    return Err(format!("invalid driver traffic: {why}"));
                }
                if let Some(status) = line.get("ended") {
                    if line.as_object().is_none_or(|fields| fields.len() != 1) {
                        return Err("unexpected fields beside driver exit".into());
                    }
                    ended = Some(status.as_i64());
                    continue;
                }
                let done = names(&line)?;
                *walks += 1;
                for step in done {
                    *steps.entry(step.to_owned()).or_default() += 1;
                }
            }
            match ended {
                Some(Some(0)) => {}
                Some(Some(code)) => wrong.push(format!("the driver {args:?} ended with {code}")),
                Some(None) => wrong.push(format!("a signal has ended the driver {args:?}")),
                None => wrong.push(format!("the driver {args:?} was not let end")),
            }
        }
        if wrong.is_empty() {
            Ok(())
        } else {
            Err(wrong.join("\n"))
        }
    }

    /// How many walks a driver with these arguments has done.
    pub fn count(&self, args: &str) -> usize {
        self.0.get(args).map_or(0, |(walks, _)| *walks)
    }

    /// The driver with these arguments has done each of these steps in so many of a hundred walks or
    /// more. spock always takes the same walks, so this is no matter of luck.
    ///
    /// # Panics
    ///
    /// If not.
    pub fn assert_often(&self, args: &str, percent: usize, steps: &[&str]) {
        let (walks, done) = self.0.get(args).expect("walks with these arguments");
        for step in steps {
            let times = done.get(*step).copied().unwrap_or(0);
            let enough = *walks > 0 && times * 100 >= percent * walks;
            assert!(enough, "{step}: {times} of {walks} walks\n{self}");
        }
    }
}

impl Display for Walks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (args, (walks, steps)) in &self.0 {
            writeln!(f, "{args}: of {walks} walks")?;
            let mut steps: Vec<_> = steps.iter().collect();
            steps.sort_by_key(|(_, times)| **times);
            for (step, times) in steps {
                let thin = if times * THIN < *walks { " (thin)" } else { "" };
                writeln!(f, "  {times} {step}{thin}")?;
            }
        }
        Ok(())
    }
}

/// What a driver did in one walk.
pub struct Walk {
    /// The steps that it took, as `spock trace` reads them, line by line.
    pub trace: Vec<Value>,
    /// The last step that it was asked for, if it refused that one.
    pub refused: Option<String>,
}

/// The walk with this number, from 1, of the only driver in `folder` with these arguments.
pub fn walk(folder: &Path, args: &str, number: usize) -> Option<Walk> {
    let mut of_it = files(folder).filter_map(|mut file| {
        let begins = file.next()?.ok()?;
        (begins["args"] == args).then_some(file)
    });
    let mut walk = of_it.next()?.nth(number.checked_sub(1)?)?.ok()?;
    names(&walk).ok()?;
    let refused = walk["refused"].as_str().map(str::to_owned);
    let trace = std::mem::take(walk["trace"].as_array_mut()?);
    Some(Walk { trace, refused })
}
