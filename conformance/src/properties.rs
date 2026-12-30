//! What the tests with generated inputs leave behind: one request and one result for each call.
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
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::asked::Asked;
use crate::evidence::{Kind, Need, On, Outcome, Ran};
use crate::monsters::abilities::{CASES, DOING, available, choice};

pub mod craft;
pub mod hours;
pub mod magic;
mod programs;
pub mod search;
pub mod skills;
pub mod turns;

/// The file with these lines, in a folder of logs.
pub const LOG: &str = "properties.jsonl";
pub const REQUESTS: &str = "properties.requests.jsonl";
pub(crate) const COMPLETE: &str = "properties.complete";

/// The two lists can agree even if both lost their last call. Require the
/// producer's independent count and the exact files it closed, once per job.
pub(crate) fn check_close(
    dir: &Path,
    commit: &str,
    on: On,
    suite: Option<&Path>,
) -> Result<(), String> {
    let bad = || format!("{}: missing or changed property record", dir.display());
    let Some(suite) = suite else {
        for name in [REQUESTS, LOG, COMPLETE] {
            if dir.join(name).try_exists().map_err(|err| err.to_string())? {
                return Err(format!("{} without a suite", bad()));
            }
        }
        return Ok(());
    };

    let read = |file: &Path| {
        fs::read_to_string(file).map_err(|err| format!("{}: {}: {err}", bad(), file.display()))
    };
    let journal = |name| {
        let path = dir.join(name);
        let lines = read(&path)?.lines().count();
        let sum = if lines == 0 {
            "empty".to_owned()
        } else {
            crate::evidence::rehearsal::digest(&path)?
        };
        Ok::<_, String>((lines, sum))
    };
    let (asked, requests) = journal(REQUESTS)?;
    let (answered, results) = journal(LOG)?;
    let tests = crate::evidence::rehearsal::digest(suite)?;
    let expected = format!("{commit}\n{on}\n{asked}\n{tests}\n{requests}\n{results}\n");
    if asked != answered || read(&dir.join(COMPLETE))? != expected {
        return Err(bad());
    }
    Ok(())
}

/// In so many cases an outcome comes up at least once, if the inputs give it once in a hundred: they
/// leave it out in one run of 20,000. In 400 cases they do in one of 60, which failed on `main` on
/// 2026-12-24.
pub const ENOUGH: u64 = 1_000;

/// How often an outcome comes up at least, in so many cases, when the inputs give it once in a
/// hundred: four standard deviations below that, and never less than once. The seed is another one
/// each time, so a bar of 1% itself fails every other run of inputs that give 1%. For less than
/// [`ENOUGH`] cases this is once, which shows something only if it is reached.
pub fn fewest(cases: u64) -> u64 {
    let expected = cases as f64 * 0.01;
    let deviation = (expected * 0.99).sqrt();
    (expected - 4.0 * deviation).ceil().max(1.0) as u64
}

/// The function that runs a property, and says so here.
const RUNS: &str = "reaches(";

/// What one property did.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// Unique within the suite process, even for repeated calls in one test.
    call: u64,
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
    /// For a shipped trigger, whether it acted in each successive paired case.
    pub actions: Vec<bool>,
    /// Some after a search round. Empty only when no reply is still due.
    pub remaining: Option<Vec<u16>>,
}

/// Most comparisons return (). A search also sends back the observation
/// that decides whether to try again, after both games have agreed.
pub enum Reply {
    Compared,
    Trigger(crate::programs::host::Reached),
    StillDue(Vec<u16>),
}

impl From<()> for Reply {
    fn from((): ()) -> Self {
        Self::Compared
    }
}

impl Property {
    pub fn record(&mut self, reply: impl Into<Reply>) {
        match reply.into() {
            Reply::Compared => {}
            Reply::Trigger(reached) => {
                // After the cap, the programs are no longer compared.
                assert!(!reached.full);
                self.actions.push(reached.did_something());
            }
            Reply::StillDue(left) => assert!(self.remaining.replace(left).is_none()),
        }
    }

    /// Record the request before the generator, its environment or its results can change it.
    pub fn new(at: &Location, asked: u64, labels: &[&str]) -> Property {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut property = Property {
            call: NEXT.fetch_add(1, Ordering::Relaxed),
            at: format!("{}:{}", at.file(), at.line()),
            test: std::thread::current().name().unwrap_or("?").to_owned(),
            asked,
            ran: 0,
            replay: false,
            seeds: Vec::new(),
            took: Duration::ZERO,
            outcomes: labels.iter().map(|name| (name.to_string(), 0)).collect(),
            actions: Vec::new(),
            remaining: None,
        };
        assert_eq!(property.outcomes.len(), labels.len(), "repeated outcome");
        // The worker has no thread name. Its skill is already in the declared labels.
        if let Some(name) = property.skill() {
            property.test = name.clone();
        }
        if let Some(log) = Asked::PropertiesLog.path() {
            // Only the producer sees this tally, before it copies out the two journals.
            append(&log.with_file_name("properties.started"), property.call);
            append(&log.with_file_name(REQUESTS), property.request());
        }
        property
    }

    fn request(&self) -> Value {
        json!({
            "call": self.call,
            "at": self.at,
            "test": self.test,
            "asked": self.asked,
            "outcomes": self.outcomes.keys().collect::<Vec<_>>(),
        })
    }

    pub fn note(&self) {
        if let Some(log) = Asked::PropertiesLog.path() {
            append(&log, self);
        }
    }

    fn read(line: &Value) -> Option<Property> {
        let word = |name: &str| line[name].as_str().map(str::to_owned);
        let seeds = line["seeds"].as_array()?.iter().map(Value::as_u64);
        let outcomes = line["outcomes"].as_object()?.iter();
        let outcomes = outcomes.map(|(outcome, times)| Some((outcome.clone(), times.as_u64()?)));
        Some(Property {
            call: line["call"].as_u64()?,
            at: word("at")?,
            test: word("test")?,
            asked: line["asked"].as_u64()?,
            ran: line["ran"].as_u64()?,
            replay: line["replay"].as_bool()?,
            seeds: seeds.collect::<Option<_>>()?,
            took: Duration::try_from_secs_f64(line["seconds"].as_f64()?).ok()?,
            outcomes: outcomes.collect::<Option<_>>()?,
            remaining: match line.get("remaining") {
                Some(list) => {
                    let numbers = list.as_array()?.iter();
                    let numbers = numbers.map(|n| u16::try_from(n.as_u64()?).ok());
                    Some(numbers.collect::<Option<_>>()?)
                }
                None => None,
            },
            actions: match line.get("actions") {
                Some(actions) => {
                    let cases = actions.as_array()?;
                    if cases.is_empty() {
                        return None;
                    }
                    cases.iter().map(Value::as_bool).collect::<Option<_>>()?
                }
                None => Vec::new(),
            },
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
        if !self.actions.is_empty() && test != crate::programs::shipped::TEST {
            Some(format!("{at}: {test}: unexpected trigger replies"))
        } else if self.replay {
            Some(format!("{at}: {test}: a case of another run, done again"))
        } else if *asked == 0 {
            Some(format!("{at}: {test}: no cases requested"))
        } else if ran < asked {
            Some(format!(
                "{at}: {test}: {ran} cases, and it asks for {asked}"
            ))
        } else if self.seeds.is_empty() {
            Some(format!("{at}: {test}: no seed"))
        } else if asked.checked_mul(self.seeds.len() as u64) != Some(*ran) {
            Some(format!("{at}: {test}: wrong number of cases for the seeds"))
        } else if self.seeds.len() as u64 > ENOUGH.div_ceil(*asked)
            || (self.outcomes.is_empty() && self.seeds.len() != 1)
        {
            Some(format!("{at}: {test}: more attempts than possible"))
        } else if self.outcomes.values().any(|count| count > ran) {
            Some(format!("{at}: {test}: an outcome in more cases than ran"))
        } else if test == "chance::an_outcome_that_never_comes_up_is_missed" {
            // The one deliberate failure must really have failed for the advertised reason.
            let expected = BTreeMap::from([("always".into(), ENOUGH), ("never".into(), 0)]);
            let correct = at.starts_with("conformance/tests/suite/chance.rs:")
                && (*asked, *ran) == (25, ENOUGH)
                && self.outcomes == expected;
            (!correct).then(|| format!("{at}: {test}: the deliberate failure is missing"))
        } else {
            let least = fewest(*ran);
            self.outcomes
                .iter()
                .find(|(_, count)| **count < least)
                .map(|(name, count)| format!("{at}: {test}: {name} in {count} cases, need {least}"))
        }
    }
}

impl fmt::Display for Property {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut line = json!({
            "call": self.call,
            "at": self.at,
            "test": self.skill().unwrap_or(&self.test),
            "asked": self.asked,
            "ran": self.ran,
            "replay": self.replay,
            "seeds": self.seeds,
            "seconds": self.took.as_secs_f64(),
            "outcomes": self.outcomes,
        });
        if !self.actions.is_empty() {
            line["actions"] = json!(self.actions);
        }
        if let Some(left) = &self.remaining {
            line["remaining"] = json!(left);
        }
        line.fmt(f)
    }
}

/// One append per line, as several threads write to the same file.
fn append(log: &Path, row: impl fmt::Display) {
    let file = fs::File::options().append(true).create(true).open(log);
    let line = format!("{row}\n");
    file.and_then(|mut file| file.write_all(line.as_bytes()))
        .unwrap_or_else(|why| panic!("{}: {why}", log.display()));
}

/// Match within a single job. Two calls can ask for the very same thing, finish out
/// of order and have different seeds. Neither can answer for the other.
pub fn folder(folder: &Path) -> Result<Vec<Property>, String> {
    let load = |name| {
        let log = folder.join(name);
        match fs::read_to_string(&log) {
            Err(why) if why.kind() == ErrorKind::NotFound => Ok(String::new()),
            text => text.map_err(|why| format!("{}: {why}", log.display())),
        }
    };
    reconcile(&load(REQUESTS)?, &load(LOG)?).map_err(|why| format!("{}: {why}", folder.display()))
}

/// Bind shared generators to the test results in their own job, before
/// combining jobs or hosts. The evidence list requires the tests themselves.
pub fn scenarios(rows: &[Property], ran: &Ran) -> Result<(), String> {
    skills::check(rows, ran)?;
    search::check(rows, ran)?;
    for plan in fixed() {
        plan.check(rows, ran)?;
    }
    programs::check(rows, ran)?;
    for row in rows {
        if !row.test.starts_with(DOING) && !completed(&row.test, ran) {
            return Err(format!(
                "{}: no successful comparison in this job",
                row.test
            ));
        }
    }
    Ok(())
}

/// The replies and other outcomes each comparison checks in both games.
pub struct Messages {
    pub test: &'static str,
    pub cases: u64,
    pub texts: &'static [(&'static str, &'static str)],
    others: &'static [&'static str],
}

impl Messages {
    pub fn labels(&self) -> Vec<&'static str> {
        let texts = self.texts.iter().map(|(name, _)| *name);
        texts.chain(self.others.iter().copied()).collect()
    }
}

/// The comparison that one successful suite test asks a shared helper for.
/// The helper may start the generator again to meet its existing thresholds.
pub struct Fixed {
    capability: &'static str,
    what: &'static str,
    pub file: &'static str,
    pub test: &'static str,
    pub cases: u64,
    pub labels: Vec<&'static str>,
}

pub fn fixed() -> impl Iterator<Item = Fixed> {
    magic::plans()
        .into_iter()
        .chain(hours::plans())
        .chain(craft::plans())
        .chain(turns::plans())
}

/// The expected tests come from the comparisons themselves. Check the
/// actual evidence list before adding incidental inventory references.
/// A Linux comparison can be required on both platforms.
pub fn registered(needs: &[Need]) -> Result<(), String> {
    use crate::programs::shipped;

    let mut listed: BTreeMap<_, _> = needs
        .iter()
        .filter(|n| n.id.source == "suite")
        .map(|n| (n.id.name.as_str(), n))
        .collect();
    let mut require = |test: &str, capability: &str, on| {
        let Some(need) = listed.remove(test) else {
            return Err(format!(
                "{test}: missing registration or repeated comparison"
            ));
        };
        if need.kind != Kind::Live
            || need.outcome != "ok"
            || need.capability != capability
            || (need.on != On::Any && need.on != on)
        {
            return Err(format!("{test}: wrong registration in evidence.tsv"));
        }
        Ok(())
    };
    for plan in fixed() {
        require(plan.test, plan.capability, On::Any)?;
    }
    for test in search::tests() {
        require(&test, "spells", On::Any)?;
    }
    for (test, capability, on) in [
        (skills::PEACE, "abilities", On::Any),
        (skills::FIGHT, "abilities", On::Any),
        (shipped::WORLD, "world", On::Any),
        (shipped::TEST, "programs", On::Linux),
        (shipped::FLAGS, "programs", On::Linux),
    ] {
        require(test, capability, on)?;
    }
    Ok(())
}

impl Fixed {
    fn check(mut self, rows: &[Property], ran: &Ran) -> Result<(), String> {
        let (test, what) = (self.test, self.what);
        let calls = calls(test, rows, ran)?;
        let row = match calls.as_slice() {
            [] => return Ok(()),
            [row] => row,
            _ => return Err(format!("{test}: repeated {what} comparison")),
        };
        let site = format!("conformance/tests/suite/{}:", self.file);
        self.labels.sort_unstable();
        let seen = row.outcomes.keys().map(String::as_str);
        if !row.at.starts_with(&site) || row.asked != self.cases || seen.ne(self.labels) {
            return Err(format!("{test}: wrong {what} comparison"));
        }
        Ok(())
    }
}

fn completed(test: &str, ran: &Ran) -> bool {
    ran.iter().any(|(id, result)| {
        id.source == "suite" && id.name == test && matches!(result, Outcome::As(s) if s == "ok")
    })
}

/// The test and its generated work must appear together. This includes a
/// Linux-listed test when a Mac actually runs it. Ignore other jobs.
fn calls<'a>(test: &str, rows: &'a [Property], ran: &Ran) -> Result<Vec<&'a Property>, String> {
    let compared = completed(test, ran);
    let calls: Vec<_> = rows.iter().filter(|row| row.test == test).collect();
    if compared && calls.is_empty() {
        return Err(format!("{test}: no generated comparisons"));
    }
    if !compared && !calls.is_empty() {
        return Err(format!("{test}: no successful comparison in this job"));
    }
    Ok(calls)
}

fn reconcile(requests: &str, results: &str) -> Result<Vec<Property>, String> {
    let mut pending = BTreeMap::new();
    if !requests.is_empty() && !requests.ends_with('\n') {
        return Err("a request breaks off in a line".into());
    }
    for line in requests.lines() {
        let request = crate::reported::value(line)?;
        let call = request["call"].as_u64().ok_or("no property call number")?;
        if pending.insert(call, request).is_some() {
            return Err(format!("repeated request for property {call}"));
        }
    }
    // Check the numbering separately. Losing both lines of an interior call must
    // be visible even when the remaining requests and results match one another.
    if pending.keys().copied().ne(0..pending.len() as u64) {
        return Err("a property call number is missing".into());
    }
    let rows = read(results)?;
    for row in &rows {
        let call = row.call;
        let request = pending
            .remove(&call)
            .ok_or_else(|| format!("no request left for property {call}"))?;
        if row.request() != request {
            return Err(format!("property {call} does not match {request}"));
        }
    }
    if let Some((_, request)) = pending.first_key_value() {
        return Err(format!("no result for {request}"));
    }
    Ok(rows)
}

/// Reads such a log.
pub fn read(text: &str) -> Result<Vec<Property>, String> {
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("it breaks off in a line".into());
    }
    let line = |line: &str| {
        let input = crate::reported::value(line).map_err(|why| format!("no property: {why}"))?;
        Property::read(&input).ok_or_else(|| format!("no property: {line}"))
    };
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
            .map(|p| {
                let labels = p.outcomes.keys().map(|key| {
                    if p.test == crate::programs::shipped::TEST {
                        crate::programs::shipped::scenario(key)
                    } else if p.remaining.is_some() {
                        // Each system has already finished its own ordered search.
                        p.test.as_str()
                    } else {
                        key.as_str()
                    }
                });
                (&p.at, &p.test, labels.collect::<Vec<_>>())
            })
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
        let cases: u128 = all.iter().map(|property| u128::from(property.ran)).sum();
        let mut wrong: Vec<String> = all.iter().filter_map(|property| property.wrong()).collect();
        let mut seeds = BTreeSet::new();
        for row in all {
            if row.seeds.iter().any(|seed| !seeds.insert(*seed)) {
                wrong.push(format!("{}: {}: repeated seed", row.at, row.test));
            }
        }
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
        if of_it
            .iter()
            .any(|row| row.test == crate::programs::shipped::TEST)
        {
            report += &programs::exemptions();
        }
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
