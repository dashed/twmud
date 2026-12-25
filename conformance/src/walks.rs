//! How often each step comes up in the walks of `spock test`.
//!
//! spock says only whether a step was done at all, in any walk. If it is done in one of a hundred, a
//! change of the spec that makes other walks can lose it, and a mistake that shows only after it is
//! missed from then on. So [`relay`] stands between spock and each driver, and counts.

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
pub fn stands_for(driver: &Path, relay: &Path, folder: &Path, name: &str) -> PathBuf {
    let link = folder.join(name);
    symlink(relay, &link).unwrap();
    fs::write(link.with_extension("driver"), driver.to_str().unwrap()).unwrap();
    link
}

/// Hands each line of spock to the driver and each answer back, and writes down for every walk which
/// steps were done in it.
pub fn relay() -> ! {
    let mut words = std::env::args_os();
    let link = PathBuf::from(words.next().unwrap());
    let args: Vec<OsString> = words.collect();
    let driver = fs::read_to_string(link.with_extension("driver")).expect("which driver is it?");
    let walks = link.with_file_name(format!("{}.walks", std::process::id()));
    let mut walks = fs::File::create(walks).unwrap();
    let mut child = Command::new(driver)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the driver");
    let (mut asks, answers) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let mut answers = BufReader::new(answers);
    let args = args.join(" ".as_ref()).into_string().unwrap();
    let mut done: Option<BTreeSet<String>> = None;
    let mut ends = |walk: Option<BTreeSet<String>>| {
        if let Some(steps) = walk {
            writeln!(walks, "{}", json!({"args": args, "steps": steps})).unwrap();
        }
    };
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        // One that is gone has no answer either, which is seen below.
        let _ = writeln!(asks, "{line}");
        let request: Value = serde_json::from_str(&line).expect("a JSON line");
        match request["op"].as_str() {
            Some("reset") => ends(done.replace(BTreeSet::new())),
            Some("quit") => break,
            _ => {}
        }
        let mut answer = String::new();
        if answers.read_line(&mut answer).unwrap() == 0 {
            break;
        }
        print!("{answer}");
        std::io::stdout().flush().unwrap();
        let took = serde_json::from_str(&answer).is_ok_and(|it: Value| it["outcome"] == "took");
        if let (Some(action), Some(done), true) = (request["action"].as_str(), &mut done, took) {
            done.insert(action.rsplit("::").next().unwrap().to_owned());
        }
    }
    ends(done);
    drop(asks);
    exit(child.wait().unwrap().code().unwrap_or(101));
}

/// A step in fewer than one of so many walks is thin.
const THIN: usize = 20;

/// In how many walks each step was done, by the arguments of the driver. Two tests with the same
/// arguments count as one.
#[derive(Debug, Default)]
pub struct Walks(BTreeMap<String, (usize, BTreeMap<String, usize>)>);

impl Walks {
    /// What the relays in `folder` have written.
    pub fn read(folder: &Path) -> Walks {
        let mut all = Walks::default();
        for file in fs::read_dir(folder).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|kind| kind != "walks") {
                continue;
            }
            for line in fs::read_to_string(file).unwrap().lines() {
                let walk: Value = serde_json::from_str(line).unwrap();
                let args = walk["args"].as_str().unwrap().to_owned();
                let (walks, steps) = all.0.entry(args).or_default();
                *walks += 1;
                for step in walk["steps"].as_array().unwrap() {
                    *steps.entry(step.as_str().unwrap().to_owned()).or_default() += 1;
                }
            }
        }
        all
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
