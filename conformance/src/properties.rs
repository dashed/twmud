//! What the tests with generated inputs leave behind: a line for each property.
//!
//! Such a test passes also when it had fewer cases than it asks for, or one that somebody wanted to see
//! again: `EPHYRA_TESTS` and `EPHYRA_REPLAY` do that, wherever they come from. libtest shows nothing of it. So
//! each property says what it did, and the job Evidence compares that with what the source asks for.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::Write;
use std::panic::Location;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

/// The file with these lines, in a folder of logs.
pub const LOG: &str = "properties.jsonl";
/// The variable that names the file for the tests. Without it they write nothing.
const WHERE: &str = "PROPERTIES_LOG";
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
        let Some(log) = std::env::var_os(WHERE) else {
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
        } else if ran < asked {
            Some(format!(
                "{at}: {test}: {ran} cases, and it asks for {asked}"
            ))
        } else {
            None
        }
    }
}

impl fmt::Display for Property {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let line = json!({
            "at": self.at,
            "test": self.test,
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

/// What these properties do not show of what the source asks for at these places, a line for each, and
/// one line of what they do show.
pub fn judge(places: &BTreeSet<String>, properties: &[Property]) -> (Vec<String>, String) {
    let ran: BTreeSet<&String> = properties.iter().map(|property| &property.at).collect();
    let missing = places.iter().filter(|place| !ran.contains(place));
    let mut wrong: Vec<String> = missing
        .map(|place| format!("{place}: no line says that this property ran"))
        .collect();
    let unknown = ran.iter().filter(|at| !places.contains(**at));
    wrong.extend(unknown.map(|at| format!("{at}: a property ran, and the source has none there")));
    wrong.extend(properties.iter().filter_map(Property::wrong));
    let cases: u64 = properties.iter().map(|property| property.ran).sum();
    let shown = format!(
        "Generated inputs: {} properties in {} places held in {cases} cases.",
        properties.len(),
        ran.len(),
    );
    (wrong, shown)
}
