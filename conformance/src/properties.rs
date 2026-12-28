//! What the tests with generated inputs leave behind: a line for each property.
//!
//! Such a test passes also when it had fewer cases than it asks for, or one that somebody wanted to see
//! again: `EPHYRA_TESTS` and `EPHYRA_REPLAY` do that, wherever they come from. libtest shows nothing of it. So
//! each property says what it did, and the job Evidence compares that with what the source asks for.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs;
use std::io::{ErrorKind, Write};
use std::panic::Location;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::asked::Asked;
use crate::evidence::{Need, On};
use crate::monsters::abilities::{CASES, DOING, available, choice};

/// The file with these lines, in a folder of logs.
pub const LOG: &str = "properties.jsonl";
/// The function that runs a property, and says so here.
const RUNS: &str = "reaches(";

/// What one property did.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// Where the source asks for it: a file, from the top of the checkout, and a line.
    pub at: String,
    /// The test that did, if its own thread ran the property.
    pub test: String,
    /// How many cases the source asks for, and how many ran.
    pub asked: u64,
    pub ran: u64,
    /// Whether one case of an earlier run was done again, and nothing else counts.
    pub replay: bool,
    /// Each time that Ephyra began, with what.
    pub seeds: Vec<u64>,
    pub took: Duration,
    /// In how many cases each outcome came up.
    pub outcomes: BTreeMap<String, u64>,
}

impl Property {
    pub fn new(at: &Location, asked: u64) -> Property {
        Property {
            at: format!("{}:{}", at.file(), at.line()),
            test: std::thread::current().name().unwrap_or("?").to_owned(),
            asked,
            ran: 0,
            replay: false,
            seeds: Vec::new(),
            took: Duration::ZERO,
            outcomes: BTreeMap::new(),
        }
    }

    /// Adds its line to the log, if somebody wants one. Many tests write to it at a time, so each does that at
    /// one go.
    pub fn note(&self) {
        let Some(log) = Asked::PropertiesLog.path() else {
            return;
        };
        let file = fs::File::options().append(true).create(true).open(&log);
        let line = format!("{self}\n");
        file.and_then(|mut file| file.write_all(line.as_bytes()))
            .unwrap_or_else(|why| panic!("{}: {why}", log.display()));
    }

    fn read(line: &str) -> Option<Property> {
        let line: Value = serde_json::from_str(line).ok()?;
        let word = |name: &str| line[name].as_str().map(str::to_owned);
        let seeds = line["seeds"].as_array()?.iter().map(Value::as_u64);
        let outcomes = line["outcomes"].as_object()?.iter();
        let outcomes = outcomes.map(|(outcome, times)| Some((outcome.clone(), times.as_u64()?)));
        Some(Property {
            at: word("at")?,
            test: word("test")?,
            asked: line["asked"].as_u64()?,
            ran: line["ran"].as_u64()?,
            replay: line["replay"].as_bool()?,
            seeds: seeds.collect::<Option<_>>()?,
            took: Duration::try_from_secs_f64(line["seconds"].as_f64()?).ok()?,
            outcomes: outcomes.collect::<Option<_>>()?,
        })
    }

    /// The two workers have no thread names. A skill is accounted for only by
    /// its own comparison, and only if both games agreed on every case.
    fn skill(&self) -> Option<&String> {
        let mut marks = self
            .outcomes
            .iter()
            .filter(|(key, _)| key.starts_with(DOING));
        let (name, count) = marks.next()?;
        (*count == self.ran && marks.next().is_none()).then_some(name)
    }

    /// Why this shows less than the source asks for.
    fn wrong(&self) -> Option<String> {
        let Property {
            at,
            test,
            asked,
            ran,
            ..
        } = self;
        if self.replay {
            Some(format!("{at}: {test}: a case of another run, done again"))
        } else if *asked == 0 {
            Some(format!("{at}: {test}: no cases requested"))
        } else if ran < asked {
            Some(format!(
                "{at}: {test}: {ran} cases, and it asks for {asked}"
            ))
        } else if self.seeds.is_empty() {
            Some(format!("{at}: {test}: no seed"))
        } else if self.outcomes.values().any(|count| count > ran) {
            Some(format!("{at}: {test}: an outcome in more cases than ran"))
        } else {
            None
        }
    }
}

impl fmt::Display for Property {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let line = json!({
            "at": self.at,
            "test": self.skill().unwrap_or(&self.test),
            "asked": self.asked,
            "ran": self.ran,
            "replay": self.replay,
            "seeds": self.seeds,
            "seconds": self.took.as_secs_f64(),
            "outcomes": self.outcomes,
        });
        line.fmt(f)
    }
}

/// What the log in a folder of logs says, if there is one: not everything that makes logs has properties.
pub fn folder(folder: &Path) -> Result<Vec<Property>, String> {
    let log = folder.join(LOG);
    let text = match fs::read_to_string(&log) {
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        text => text.map_err(|why| why.to_string()),
    };
    let read = text.and_then(|text| read(&text));
    read.map_err(|why| format!("{}: {why}", log.display()))
}

/// Reads such a log.
pub fn read(text: &str) -> Result<Vec<Property>, String> {
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("it breaks off in a line".into());
    }
    let line = |line| Property::read(line).ok_or_else(|| format!("no property: {line}"));
    text.lines().map(line).collect()
}

/// Every place in the tests below `folder` that asks for a property, by the name that the checkout has for
/// it. A place counts, and not a test: some tests share one, and some have more.
pub fn places(top: &Path, folder: &str) -> Result<BTreeSet<String>, String> {
    let mut places = BTreeSet::new();
    let entries = fs::read_dir(top.join(folder)).map_err(|why| format!("{folder}: {why}"))?;
    for entry in entries {
        let entry = entry.map_err(|why| format!("{folder}: {why}"))?;
        let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            places.extend(self::places(top, &name)?);
        } else if name.ends_with(".rs") {
            let text = fs::read_to_string(entry.path()).map_err(|why| format!("{name}: {why}"))?;
            let lines = text.lines().zip(1..);
            let asks = lines.filter(|(line, _)| asks(line));
            places.extend(asks.map(|(_, number)| format!("{name}:{number}")));
        }
    }
    Ok(places)
}

fn asks(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or_default();
    code.match_indices(RUNS).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        before.is_none_or(|c| !c.is_alphanumeric() && !"_.\"`".contains(c)) && !code.contains("fn ")
    })
}

/// These workers share one call site. Derive the obligations from the same tables
/// as the two comparisons, including on a Mac with no Linux report beside it.
fn missing_skills(rows: &[&Property], needs: &[Need]) -> Vec<String> {
    let compared = |n: &Need| n.id.source == "suite" && n.id.name.starts_with(DOING);
    if !needs.iter().any(compared) {
        return Vec::new();
    }
    let full = rows.iter().filter(|row| row.asked == CASES);
    let seen: BTreeSet<_> = full.filter_map(|row| row.skill()).collect();
    available()
        .into_iter()
        .map(choice)
        .filter(|name| !seen.contains(name))
        .map(|name| format!("{name}: no record of {CASES} cases"))
        .collect()
}

/// With both systems present, ask for the same property calls and outcome names from a Mac,
/// except where the suite itself only runs on Linux. Seeds and retries may differ.
fn missing_on_mac(runs: &[(On, Vec<Property>)], needs: &[Need]) -> Vec<String> {
    let linux_only = needs
        .iter()
        .filter(|n| n.id.source == "suite" && n.on == On::Linux);
    let exempt: BTreeSet<_> = linux_only.map(|n| n.id.name.as_str()).collect();
    let seen = |system| {
        let here = runs.iter().filter(|(from, _)| *from == system);
        here.flat_map(|(_, rows)| rows)
            .map(|p| (&p.at, &p.test, p.outcomes.keys().collect::<Vec<_>>()))
            .collect::<BTreeSet<_>>()
    };
    let (linux, mac) = (seen(On::Linux), seen(On::Macos));
    linux
        .difference(&mac)
        .filter(|(_, name, _)| !exempt.contains(name.as_str()))
        .map(|(at, name, labels)| format!("{at}: {name}: no record with outcomes {labels:?}"))
        .collect()
}

/// What the properties in these logs did, by the system that each is from, against the places that ask for
/// one: what is missing or wrong, and a report that names it too. Each system is judged by itself, or one
/// could hide what is missing on the other.
pub fn judge(
    places: &BTreeSet<String>,
    runs: &[(On, Vec<Property>)],
    needs: &[Need],
) -> (Vec<String>, String) {
    let (mut problems, mut report) = (Vec::new(), String::new());
    let systems: BTreeSet<On> = runs.iter().map(|(from, _)| *from).collect();
    for system in systems {
        let of_it = runs.iter().filter(|(from, _)| *from == system);
        let of_it: Vec<&Property> = of_it.flat_map(|(_, properties)| properties).collect();
        let all = &of_it;
        let ran: BTreeSet<&String> = all.iter().map(|property| &property.at).collect();
        let cases: u64 = all.iter().map(|property| property.ran).sum();
        let mut wrong: Vec<String> = all.iter().filter_map(|property| property.wrong()).collect();
        wrong.extend(missing_skills(all, needs));
        let unknown = ran.iter().filter(|at| !places.contains(**at));
        wrong.extend(
            unknown.map(|at| format!("{at}: a property ran, and the source has none there")),
        );
        // Some tests run on Linux only, and none with generated inputs on a Mac only.
        if system == On::Macos {
            wrong.extend(missing_on_mac(runs, needs));
        } else {
            let missing = places.iter().filter(|place| !ran.contains(place));
            wrong.extend(missing.map(|at| format!("{at}: no line says that this property ran")));
        }
        let (all, ran, there) = (all.len(), ran.len(), places.len());
        writeln!(
            report,
            "Generated inputs on {system}: {all} properties at {ran} of the {there} places in the source, \
             with {cases} cases.\n"
        )
        .unwrap();
        for why in wrong {
            writeln!(report, "- {why}").unwrap();
            problems.push(format!("on {system}: {why}"));
        }
        report += &seldom(&of_it);
    }
    (problems, report)
}

/// An outcome that comes up less often than this, in percent of the cases, is named. `reaches` fails if one
/// is far below one percent, and so the next that is missed by chance is one of these.
const SELDOM: f64 = 2.0;
/// The tests of `reaches` itself have rare outcomes on purpose.
const ON_PURPOSE: &str = "chance::";

/// The rarest outcomes, which are nobody's fault yet: one line that says how many there are and which one is
/// the rarest, and all of them behind it.
fn seldom(properties: &[&Property]) -> String {
    let mut all = Vec::new();
    let counted = properties.iter().filter(|property| property.ran > 0);
    for property in counted.filter(|property| !property.test.starts_with(ON_PURPOSE)) {
        for (outcome, times) in &property.outcomes {
            let share = *times as f64 * 100.0 / property.ran as f64;
            all.push((share, &property.test, outcome));
        }
    }
    all.retain(|(share, ..)| *share < SELDOM);
    all.sort_by(|(one, ..), (other, ..)| one.total_cmp(other));
    let Some((least, _, rarest)) = all.first() else {
        return String::new();
    };
    let many = all.len();
    let mut report = format!(
        "\n<details><summary>{many} outcomes came up in less than {SELDOM} % of their cases, the rarest in \
         {least:.2} %: {rarest}</summary>\n\n"
    );
    for (share, test, outcome) in &all {
        writeln!(report, "- {share:.2} % {test}: {outcome}").unwrap();
    }
    report + "\n</details>\n"
}
