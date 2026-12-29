//! Runs spock, and believes it only when all that it leaves behind fits together.
//!
//! A report that looks good shows little by itself. spock may have ended with an error after it, or have
//! done fewer walks than somebody asked for, or none; a driver may have broken when nobody looked any more;
//! and a mistake that has to be noticed may have been noticed for another reason. So whoever wants to know
//! what comes of a `test` block says all that has to come of it, with [`agrees`], [`differs`] or
//! [`refuses`], and nobody else in these tests starts spock.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::walks::{self, Walks};
use crate::{repo, scratch};

/// What has to come of a `test` block.
#[derive(Clone, Debug)]
pub struct Expected {
    test: String,
    /// The steps that no walk takes. Only a block with `coverage = partial` may have any.
    never: BTreeSet<String>,
    /// If a walk has to go wrong, where and how.
    wrong: Option<Wrong>,
}

/// How a walk leaves the model, at its last step.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Wrong {
    /// In these fields, what the driver said is not what the model has. Without fields, the model does not
    /// have the step there at all.
    Differs {
        step: String,
        fields: BTreeSet<String>,
    },
    /// The model has the step there, and the driver refused it.
    Refuses { step: String },
}

impl Wrong {
    /// What spock calls it.
    fn name(&self) -> &'static str {
        match self {
            Wrong::Differs { .. } => "diverges",
            Wrong::Refuses { .. } => "refused_enabled",
        }
    }
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(ToString::to_string).collect()
}

/// All the walks of this block go as the model says, and each step comes up.
pub fn agrees(test: &str) -> Expected {
    let (test, never, wrong) = (test.to_owned(), BTreeSet::new(), None);
    Expected { test, never, wrong }
}

/// A walk of this block goes wrong at this step, `Type::step`: in these fields, each by its path, and in no
/// others. Without fields, the driver has done a step that the model does not allow there.
pub fn differs(test: &str, step: &str, fields: &[&str]) -> Expected {
    let (step, fields) = (step.to_owned(), set(fields));
    let wrong = Some(Wrong::Differs { step, fields });
    Expected {
        wrong,
        ..agrees(test)
    }
}

/// A walk of this block comes to where the model has this step, `Type::step`, and the driver refuses it.
pub fn refuses(test: &str, step: &str) -> Expected {
    let step = step.to_owned();
    let wrong = Some(Wrong::Refuses { step });
    Expected {
        wrong,
        ..agrees(test)
    }
}

impl Expected {
    /// No walk takes these steps, and all the others come up.
    #[must_use]
    pub fn without(self, steps: &[&str]) -> Expected {
        let never = set(steps);
        Expected { never, ..self }
    }
}

/// The reports of a run of spock with `--json`, of tests or of models, if the way in which it ended fits
/// them: with 0 if all of them passed, and with 1 if one did not. Whether one did is still to be seen.
pub fn reports(text: &str, code: Option<i32>) -> Result<Vec<Value>, String> {
    let reports: Vec<Value> = if text.starts_with('[') {
        crate::reported::array(text).map_err(|why| format!("no list of reports: {why}"))?
    } else {
        let reports = text.lines().map(crate::reported::value);
        reports
            .collect::<Result<_, _>>()
            .map_err(|why| format!("no report in each line: {why}"))?
    };
    let failed = reports.iter().filter(|r| r["passed"] != true).count();
    match (code, failed) {
        _ if reports.is_empty() => Err("it reports nothing".into()),
        (Some(0), 0) | (Some(1), 1..) => Ok(reports),
        (Some(code), _) => Err(format!(
            "it ended with {code}, and {failed} of its {} reports say that something failed",
            reports.len()
        )),
        (None, _) => Err("a signal has ended it".into()),
    }
}

/// What spock counted must support its verdict, also when a broken rule is expected.
/// A failed model is still reported with its actual outcome and the rule it expected.
pub(crate) fn model_outcome(report: &Value) -> Result<String, &'static str> {
    let outcome = &report["outcome"];
    let kind = outcome["kind"].as_str().ok_or("no report of a model")?;
    let found = match outcome["name"].as_str() {
        Some(rule) => format!("{kind}({rule})"),
        None => kind.to_owned(),
    };
    if report["passed"] == false {
        return Ok(found);
    }
    // A symbolic model also expects "ok". Spock calls the successful outcome "proved".
    let expected = if found == "proved" { "ok" } else { &found };
    if report["passed"] != true
        || report["version"] != 1
        || report["expected"] != expected
        || report["expectation_matched"] != true
    {
        return Err("inconsistent spock verdict");
    }
    let unchecked = report["unchecked"].as_array();
    if unchecked.is_none_or(|a| !a.is_empty()) {
        return Err("the list of unchecked rules is missing or not empty");
    }
    if found == "proved" {
        let required = report["obligations"].as_u64().unwrap_or(0);
        let proved = report["proved"].as_u64();
        if required == 0
            || proved != Some(required)
            || report["failed"] != 0
            || report["unknown"] != 0
            || ["generated", "distinct", "trace"]
                .iter()
                .any(|key| report.get(*key).is_some())
        {
            return Err("not all obligations were proved");
        }
    } else {
        let states = report["distinct"].as_u64().unwrap_or(0);
        let trace = report["trace"].as_array().ok_or("missing trace")?;
        if states == 0
            || report["generated"].as_u64().unwrap_or(0) < states
            || trace.is_empty() != (found == "ok")
            || ["obligations", "proved", "failed", "unknown"]
                .iter()
                .any(|key| report.get(*key).is_some())
            || !trace.iter().enumerate().all(|(i, step)| {
                let action = step.get("action");
                let legal = if i == 0 {
                    action.is_some_and(Value::is_null)
                } else {
                    action
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty())
                };
                legal && step["state"].is_object() && step["args"].is_array()
            })
        {
            return Err("inconsistent spock exploration");
        }
    }
    Ok(found)
}

/// All the models of a spec, checked: each does what its `expect` says.
pub fn check(spec: &str) -> Result<Vec<Value>, String> {
    let output = Command::new("spock")
        .args(["check", spec, "--no-cache", "--json"])
        .current_dir(repo())
        .output()
        .map_err(|why| format!("{START}: {why}"))?;
    let reports = reports(
        &String::from_utf8_lossy(&output.stdout),
        output.status.code(),
    )?;
    for report in &reports {
        if report["passed"] != true || report["spec"] != spec {
            return Err(format!("{report:#}"));
        }
        model_outcome(report).map_err(|why| format!("{why}: {report:#}"))?;
    }
    Ok(reports)
}

const START: &str = "run spock, version 0.18, which has to be on the PATH";

/// `spock test` of a spec: with which drivers, and what of it.
#[derive(Clone, Debug)]
pub struct Test {
    spec: String,
    spock: PathBuf,
    relay: PathBuf,
    drivers: Vec<(String, PathBuf)>,
    environment: Vec<(OsString, OsString)>,
    only: Option<Only>,
}

/// One block, with so many seeds, by so many of spock at a time.
#[derive(Clone, Debug)]
struct Only {
    test: String,
    seeds: usize,
    at_once: usize,
}

impl Only {
    /// The one division used to ask for a part and to check both of its reports.
    fn share(&self, n: usize) -> std::ops::Range<usize> {
        let start = |part: usize| self.seeds * part / self.at_once;
        start(n)..start(n + 1)
    }
}

/// A `test` block, as spock lists it.
struct Block {
    name: String,
    model: String,
    args: String,
    seeds: usize,
    expect: String,
}

impl Test {
    /// All the blocks of a spec, with the seeds that it has for each. `relay` is a program that only calls
    /// [`walks::relay`].
    pub fn of(spec: &str, relay: &Path) -> Test {
        Test {
            spec: spec.to_owned(),
            spock: "spock".into(),
            relay: relay.to_owned(),
            drivers: Vec::new(),
            environment: Vec::new(),
            only: None,
        }
    }

    /// The program behind the name that the spec has for a driver.
    #[must_use]
    pub fn driver(mut self, entry: &str, program: impl AsRef<Path>) -> Test {
        let program = program.as_ref().to_owned();
        self.drivers.push((entry.to_owned(), program));
        self
    }

    /// What the drivers find in their environment.
    #[must_use]
    pub fn env(mut self, name: &str, value: impl AsRef<OsStr>) -> Test {
        let value = value.as_ref().to_owned();
        self.environment.push((name.into(), value));
        self
    }

    /// Only this block, with so many seeds, which so many processes share. One of them alone may leave out a
    /// step, so this is for a block with `coverage = partial`; together they have to take each.
    #[must_use]
    pub fn only(mut self, test: &str, seeds: usize, at_once: usize) -> Test {
        let test = test.to_owned();
        self.only = Some(Only {
            test,
            seeds,
            at_once,
        });
        self
    }

    /// Another program in place of spock.
    #[must_use]
    pub fn by(mut self, spock: &Path) -> Test {
        spock.clone_into(&mut self.spock);
        self
    }

    /// How often each step came up, if exactly this came of the blocks, in the order of the spec.
    ///
    /// # Panics
    ///
    /// If anything else did.
    pub fn gives(&self, expected: &[Expected]) -> Walks {
        self.run(expected)
            .unwrap_or_else(|why| panic!("{}: {why}", self.spec))
    }

    /// One block in its own test, after checking the whole list in declaration order.
    /// Keep its seed count and let one driver take all its walks in order.
    pub fn gives_one(self, expected: &[Expected], at: usize) -> Walks {
        assert!(self.only.is_none());
        let blocks = self
            .matching(expected)
            .unwrap_or_else(|why| panic!("{}: {why}", self.spec));
        let block = &blocks[at];
        self.only(&block.name, block.seeds, 1)
            .gives(std::slice::from_ref(&expected[at]))
    }

    fn matching(&self, expected: &[Expected]) -> Result<Vec<Block>, String> {
        let blocks = self.blocks()?;
        let has: Vec<&str> = blocks.iter().map(|b| b.name.as_str()).collect();
        let wanted: Vec<&str> = expected.iter().map(|e| e.test.as_str()).collect();
        if has != wanted {
            return Err(format!("it has the tests {has:?}, and not {wanted:?}"));
        }
        Ok(blocks)
    }

    /// The same, or what is wrong. What the drivers had to say is printed.
    pub fn run(&self, expected: &[Expected]) -> Result<Walks, String> {
        let blocks = self.matching(expected)?;
        let at_once = self.only.as_ref().map_or(1, |only| only.at_once);
        let split = self.only.as_ref().filter(|only| only.at_once > 1);
        if let Some(only) = &self.only {
            if blocks.len() != 1 || at_once == 0 || at_once > only.seeds {
                return Err("need one block and at least one seed per part".to_owned());
            }
            if split.is_some() && expected[0].wrong.is_some() {
                return Err("look for the first wrong walk in one part".to_owned());
            }
        }
        let folder = scratch("walks");
        let folders: Vec<PathBuf> = (0..at_once).map(|n| folder.join(n.to_string())).collect();
        let parts = std::thread::scope(|scope| {
            let parts = folders.iter().enumerate();
            let running: Vec<_> = parts
                .map(|(n, folder)| scope.spawn(move || self.part(n, folder)))
                .collect();
            let ended = running.into_iter().map(|part| part.join());
            ended
                .map(|part| part.expect("no panic"))
                .collect::<Result<Vec<_>, _>>()
        })?;

        // One for each block, and no other.
        for reports in &parts {
            if reports.len() != blocks.len() {
                let (said, has) = (reports.len(), blocks.len());
                return Err(format!("it reports {said} tests, and not {has}"));
            }
        }

        let mut all = Walks::default();
        let ended = folders.iter().enumerate().try_for_each(|(part, folder)| {
            let Some(only) = split else {
                return all.add(folder);
            };
            let args = &blocks[0].args;
            let before = all.count(args);
            all.add(folder)?;
            let took = all.count(args) - before;
            let wanted = only.share(part).len();
            if took != wanted {
                return Err(format!("part {part} took {took} walks, not {wanted}"));
            }
            Ok(())
        });
        println!("{all}");
        // How many walks a driver with these arguments has to have done.
        let mut done: BTreeMap<&str, usize> = BTreeMap::new();
        let mut wrong = Vec::new();
        for (n, (block, expected)) in blocks.iter().zip(expected).enumerate() {
            let of_it: Vec<&Value> = parts.iter().map(|reports| &reports[n]).collect();
            if let Err(why) = self.came_of(block, expected, &of_it, &folder.join("0")) {
                wrong.push(format!("{}: {why}", block.name));
            }
            if expected.wrong.is_none() {
                *done.entry(&block.args).or_default() += block.seeds;
            }
        }
        for (args, seeds) in done {
            let walks = all.count(args);
            if walks != seeds {
                wrong.push(format!(
                    "the driver {args:?} was led on {walks} walks, not {seeds}"
                ));
            }
        }
        // Said last: a driver that breaks is seldom the first thing that is wrong.
        wrong.extend(ended.err());
        if !wrong.is_empty() {
            return Err(wrong.join("\n"));
        }
        fs::remove_dir_all(&folder).map_err(|why| why.to_string())?;
        Ok(all)
    }

    /// What spock is to run, before it says so itself: the blocks that the spec has.
    fn blocks(&self) -> Result<Vec<Block>, String> {
        let mut list = self.command();
        let list = list.arg("--list").output();
        let list = list.map_err(|why| format!("{START}: {why}"))?;
        let text = String::from_utf8_lossy(&list.stdout);
        if !list.status.success() {
            let said = String::from_utf8_lossy(&list.stderr);
            return Err(format!("its tests cannot be listed: {text}{said}"));
        }
        let read = |block: &Value| {
            let word = |name: &str| Some(block[name].as_str()?.to_owned());
            let args = block["args"].as_array()?.iter().map(Value::as_str);
            let args: Vec<&str> = args.collect::<Option<_>>()?;
            let seeds = usize::try_from(block["seeds"].as_u64()?).ok()?;
            Some(Block {
                name: word("name")?,
                model: word("model")?,
                args: args.join(" "),
                seeds: self.only.as_ref().map_or(seeds, |only| only.seeds),
                expect: word("expect")?,
            })
        };
        let blocks = crate::reported::array(&text)?;
        let blocks: Option<Vec<Block>> = blocks.iter().map(read).collect();
        blocks.ok_or(format!("no list of tests: {text}"))
    }

    fn command(&self) -> Command {
        let mut spock = Command::new(&self.spock);
        spock.args(["test", &self.spec, "--json"]);
        if let Some(only) = &self.only {
            spock.args(["--test", &only.test]);
        }
        let environment = self.environment.iter().map(|(name, value)| (name, value));
        spock.envs(environment).current_dir(repo());
        spock
    }

    /// The reports of one of the processes, with its walks in `folder`.
    fn part(&self, number: usize, folder: &Path) -> Result<Vec<Value>, String> {
        fs::create_dir(folder).map_err(|why| why.to_string())?;
        let mut spock = self.command();
        if let Some(only) = &self.only {
            let share = only.share(number);
            spock.args(["--seed-start", &share.start.to_string()]);
            spock.args(["--seeds", &share.len().to_string()]);
        }
        for (entry, driver) in &self.drivers {
            let link = walks::stands_for(driver, &self.relay, folder);
            spock.args(["--entry-bin", &format!("{entry}={}", link.display())]);
        }
        let output = spock.output().map_err(|why| format!("{START}: {why}"))?;
        let text = String::from_utf8_lossy(&output.stdout);
        // Why a driver ended early stands only here.
        println!("{text}\n{}", String::from_utf8_lossy(&output.stderr));
        reports(&text, output.status.code()).map_err(|why| format!("spock: {why}\n{text}"))
    }

    /// Whether this came of a block, by the report of each process, of which the first has its walks in
    /// `folder`.
    fn came_of(
        &self,
        block: &Block,
        expected: &Expected,
        reports: &[&Value],
        folder: &Path,
    ) -> Result<(), String> {
        let actual = expected.wrong.as_ref().map_or("ok", Wrong::name);
        if block.expect != actual {
            return Err(format!("the spec expects {}, not {actual}", block.expect));
        }
        let mut seeds = 0usize;
        let mut never: Option<BTreeSet<String>> = None;
        for (part, report) in reports.iter().enumerate() {
            let is = [&report["name"], &report["expected"], &report["actual"]];
            if is != [&block.name, &block.expect, actual] || report["passed"] != true {
                let why = report["detail"].as_str().unwrap_or_default();
                return Err(format!("it should be {actual}: {report:#}\n{why}"));
            }
            let run = report["seeds_run"].as_u64().ok_or("no seed count")?;
            let run = usize::try_from(run).map_err(|why| why.to_string())?;
            if run == 0 {
                return Err("no seed was tried".to_owned());
            }
            if let Some(only) = self.only.as_ref().filter(|only| only.at_once > 1) {
                let wanted = only.share(part).len();
                if run != wanted {
                    return Err(format!("part {part} reported {run} seeds, not {wanted}"));
                }
            }
            seeds = seeds.checked_add(run).ok_or("too many seeds")?;
            let listed = report["missing_actions"].as_array().ok_or("which steps?")?;
            let mut missing = BTreeSet::new();
            for entry in listed {
                let name = entry.as_str().ok_or("invalid missing action")?;
                if name.is_empty() || !missing.insert(name.to_owned()) {
                    return Err("empty or duplicate missing action".to_owned());
                }
            }
            never = Some(match never {
                Some(before) => &before & &missing,
                None => missing,
            });
        }
        let Some(wrong) = &expected.wrong else {
            return if seeds != block.seeds {
                Err(format!("it ran {seeds} seeds, not {}", block.seeds))
            } else if never.as_ref() != Some(&expected.never) {
                let expected = &expected.never;
                Err(format!(
                    "no walk takes {never:?}, which should be {expected:?}"
                ))
            } else {
                Ok(())
            };
        };
        // The walks of spock end with the first that goes wrong. The others make that one shorter.
        let walk = walks::walk(folder, &block.args, seeds).ok_or("the walk is not there")?;
        let found = match (wrong, walk.refused) {
            (Wrong::Refuses { .. }, None) => return Err("it refused nothing at the end".into()),
            (Wrong::Refuses { .. }, Some(step)) => BTreeSet::from([Wrong::Refuses { step }]),
            (Wrong::Differs { .. }, _) => self.goes_wrong(&block.model, &walk.trace, folder)?,
        };
        if found != BTreeSet::from([wrong.clone()]) {
            return Err(format!("it goes wrong elsewhere: {found:?}, not {wrong:?}"));
        }
        Ok(())
    }

    /// Where and how this walk leaves the model at its last step: in one way, or in some if the walk so far
    /// leaves open where in the model it is.
    fn goes_wrong(
        &self,
        model: &str,
        trace: &[Value],
        folder: &Path,
    ) -> Result<BTreeSet<Wrong>, String> {
        let lines: String = trace.iter().map(|line| format!("{line}\n")).collect();
        let file = folder.join("trace.jsonl");
        fs::write(&file, lines).map_err(|why| why.to_string())?;
        let output = Command::new("spock")
            .args(["trace", &self.spec])
            .arg(&file)
            .args(["--model", model, "--json"])
            .current_dir(repo())
            .output()
            .map_err(|why| format!("{START}: {why}"))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let report = crate::reported::value(&text)?;
        let outcome = &report["outcome"];
        let is_last = outcome["line"].as_u64() == Some(trace.len() as u64);
        // 14: no behavior matches.
        if output.status.code() != Some(14) || outcome["kind"] != "diverges" || !is_last {
            return Err(format!("the walk does not go wrong at its end:\n{text}"));
        }
        let step = trace.last().and_then(|line| line["action"].as_str());
        let step = step.ok_or("the walk goes wrong before its first step")?;
        let misses = outcome["misses"].as_array().ok_or("no reason")?;
        let wrong = misses.iter().map(|miss| {
            let differences = miss["why"]["differences"].as_array();
            let paths = differences
                .into_iter()
                .flatten()
                .map(|d| d["path"].as_str());
            let paths = paths.map(|path| path.unwrap_or("?").to_owned());
            Wrong::Differs {
                step: step.to_owned(),
                fields: paths.collect(),
            }
        });
        Ok(wrong.collect())
    }
}
