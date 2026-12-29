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
    let mut read = |line: &str| match crate::reported::value(line) {
        Ok(value) => Some(value),
        Err(why) => {
            invalid = Some(why);
            None
        }
    };
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        // Neither the driver nor spock must act on the last of two keys.
        let Some(request) = read(&line) else { break };
        // One that is gone has no answer either, which is seen below.
        let _ = writeln!(asks, "{line}");
        if request["op"] == "quit" {
            break;
        }
        let mut answer = String::new();
        if answers.read_line(&mut answer).unwrap() == 0 {
            break;
        }
        let Some(reply) = read(&answer) else { break };
        print!("{answer}");
        std::io::stdout().flush().unwrap();
        let state = &reply["state"];
        if request["op"] == "reset" {
            let begins = Walk {
                trace: vec![json!({"state": state})],
                refused: None,
            };
            ends(walk.replace((BTreeSet::new(), begins)));
        } else if let (Some(action), Some((steps, walk))) = (request["action"].as_str(), &mut walk)
        {
            let took = reply["outcome"].as_str().unwrap_or("took") == "took";
            walk.refused = (!took).then(|| action.to_owned());
            if took {
                steps.insert(action.rsplit("::").next().unwrap().to_owned());
                let line = json!({"action": action, "args": request["args"], "state": state});
                walk.trace.push(line);
            }
        }
    }
    ends(walk);
    drop(asks);
    if invalid.is_some() {
        drop(answers);
    }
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
                let done = line["steps"].as_array().ok_or("no steps in a walk")?;
                *walks += 1;
                for step in done {
                    *steps.entry(step.as_str().unwrap().to_owned()).or_default() += 1;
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
            let enough = times * 100 >= percent * walks;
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
    let refused = walk["refused"].as_str().map(str::to_owned);
    let trace = std::mem::take(walk["trace"].as_array_mut()?);
    Some(Walk { trace, refused })
}
