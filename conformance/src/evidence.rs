//! `evidence.tsv`: what must have run, and with what outcome, before a green tick means anything.
//!
//! A test that is deleted, renamed, ignored or left out of the build does not fail, and nor does a
//! model that is gone. So the list is compared with the logs of what ran: the output of
//! `cargo test`, log-models.sh, `node --test`, spec/check-charts.sh, prove.sh,
//! prove-lean.sh and doc-tests.sh. README.md explains the columns.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::inventory::{Row, SWEEP};
use crate::{properties, spock};

pub mod promotion;
pub mod rehearsal;
pub mod timing;

pub const COLUMNS: &str = "capability\tkind\tsource\tname\toutcome\ton";
/// The outcome of a test that passed and of a model whose rules hold.
const OK: &str = "ok";
/// The conformance suite, as cargo calls its program.
const SUITE: &str = "suite";
/// The examples in a crate's documentation, with the crate behind it.
const EXAMPLES: &str = "doc-tests of ";
/// Why a test was ignored, when nobody says.
const NO_REASON: &str = "no reason";
/// The file in each folder of logs that says which commit they are about.
const COMMIT: &str = "commit";
/// And the one that says on which system they were made: see start-logs.sh.
const SYSTEM: &str = "system";
/// What makes the proofs, and runs on Linux only.
const PROVERS: [&str; 4] = ["kani", "lean", "prove-lean.sh", "translate.sh"];
/// What the test harness of Rust says of a test after a minute, and cannot be told to say sooner.
const OVER_A_MINUTE: &str = " has been running for over 60 seconds";
/// The first line of `slow.tsv`.
const SLOW_COLUMNS: &str = "source\tname\twhy";

/// What a piece of evidence can show. One kind does not replace another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A model checker tried every state of a small model. It says nothing of the programs.
    Model,
    /// Kani or Lean showed something of the Rust code itself, for every input.
    Proof,
    /// The compiler refused what goes around the owner of something.
    Refused,
    /// Steps of the real programs, recorded or asked for, were compared with a model.
    Trace,
    /// A test of the real programs, with expectations of its own.
    Live,
    /// The version of a model checker, which the first two depend on.
    Tool,
}

/// The systems that a piece of evidence can come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum On {
    Any,
    Linux,
    Macos,
}

impl On {
    /// The system that this runs on.
    pub fn here() -> On {
        if cfg!(target_os = "macos") {
            On::Macos
        } else {
            On::Linux
        }
    }

    fn includes(self, system: On) -> bool {
        self == On::Any || self == system
    }

    /// The other system, whose evidence this one cannot give.
    fn other(self) -> On {
        if self == On::Macos {
            On::Linux
        } else {
            On::Macos
        }
    }
}

macro_rules! words {
    ($type:ident { $($variant:ident = $word:literal),+ }) => {
        impl $type {
            fn parse(word: &str) -> Result<$type, String> {
                match word {
                    $($word => Ok($type::$variant),)+
                    _ => Err(format!("{word:?} is none of {:?}", [$($word),+])),
                }
            }
        }
        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str(match self { $($type::$variant => $word),+ })
            }
        }
    };
}
words!(Kind {
    Model = "model",
    Proof = "proof",
    Refused = "refused",
    Trace = "trace",
    Live = "live",
    Tool = "tool"
});
words!(On { Any = "any", Linux = "linux", Macos = "macos" });

/// What ran: the program, file or folder that has it, and its name there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id {
    pub source: String,
    pub name: String,
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {}", self.source, self.name)
    }
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub capability: String,
    pub kind: Kind,
    pub id: Id,
    pub outcome: String,
    pub on: On,
}

/// What a log says of one test or model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It did what it should: `ok`, or the rule that a model was expected to break, as the spec
    /// writes it.
    As(String),
    Failed(String),
    /// It was there and did not run, for this reason.
    Ignored(String),
    /// It took more than a minute, whatever came of it. Only [`too_slow`] looks at that.
    Slow,
}

pub type Ran = Vec<(Id, Outcome)>;

fn id(source: &str, name: &str) -> Id {
    Id {
        source: source.to_owned(),
        name: name.to_owned(),
    }
}

/// The cells of a line, if there are `N` and none is empty.
fn cells<const N: usize>(line: &str) -> Result<[&str; N], String> {
    let cells: Vec<&str> = line.split('\t').collect();
    if cells.iter().any(|c| c.trim() != *c || c.is_empty()) {
        return Err("an empty cell, or spaces around one".into());
    }
    let found = cells.len();
    cells
        .try_into()
        .map_err(|_| format!("{found} columns, not {N}"))
}

/// The producer determines which claim its result can support. A model proof is
/// still about a model. A compiler refusal is one numbered rustdoc example.
fn shows(id: &Id, result: &str) -> Option<Kind> {
    let source = id.source.as_str();
    let named = |prefix: &str| {
        result
            .strip_prefix(prefix)
            .and_then(|rule| rule.strip_suffix(')'))
            .is_some_and(|rule| !rule.is_empty())
    };
    match source {
        "tool" => Some(Kind::Tool),
        "rehearsal" => Some(Kind::Live),
        "kani" => matches!(result, "proved" | "refuted").then_some(Kind::Proof),
        "lean" if result != OK => (result == "proved" || named("refuted(")).then_some(Kind::Proof),
        s if s.ends_with(".spock") => {
            let rule = named("invariant(") || named("step_property(") || named("property(");
            (matches!(result, OK | "proved") || rule).then_some(Kind::Model)
        }
        s if s.starts_with(EXAMPLES) => {
            let (item, ordinal) = id.name.rsplit_once(" #")?;
            if result != OK
                || item.is_empty()
                || item.contains(" #")
                || ordinal.starts_with('0')
                || !ordinal.bytes().all(|c| c.is_ascii_digit())
                || ordinal.parse::<usize>().is_err()
            {
                return None;
            }
            Some(if item.ends_with(" - compile fail") {
                Kind::Refused
            } else {
                Kind::Live
            })
        }
        _ if chart(id) => (result == OK || named("invariant(")).then_some(Kind::Model),
        _ => (result == OK).then_some(Kind::Live),
    }
}

fn chart(id: &Id) -> bool {
    id.name.ends_with(".cfg")
        && id.source != SUITE
        && !id.source.ends_with(".mjs")
        && !id.source.starts_with(EXAMPLES)
        && !PROVERS.contains(&id.source.as_str())
}

/// Read `evidence.tsv`.
pub fn needs(text: &str) -> Result<Vec<Need>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(COLUMNS) {
        return Err(format!("the first line is not {COLUMNS:?}"));
    }
    let mut needs = Vec::new();
    let mut seen = BTreeSet::new();
    for line in lines {
        let need = || -> Result<Need, String> {
            let [capability, kind, source, name, outcome, on] = cells(line)?;
            Ok(Need {
                capability: capability.to_owned(),
                kind: Kind::parse(kind)?,
                id: id(source, name),
                outcome: outcome.to_owned(),
                on: On::parse(on)?,
            })
        };
        let need = need().map_err(|why| format!("{line:?}: {why}"))?;
        // Or a Mac would miss it for ever.
        if PROVERS.contains(&need.id.source.as_str()) && need.on != On::Linux {
            return Err(format!("{line:?}: {} runs on linux only", need.id.source));
        }
        let kind = shows(&need.id, &need.outcome);
        // The suite's trace comparisons run as ordinary cargo tests.
        let trace = need.id.source == SUITE && need.kind == Kind::Trace;
        if kind != Some(need.kind) && !(trace && kind == Some(Kind::Live)) {
            return Err(format!("{line:?}: wrong claim for {}", need.id));
        }
        if !seen.insert(need.id.clone()) {
            return Err(format!("{} is there twice", need.id));
        }
        needs.push(need);
    }
    if needs.is_empty() {
        return Err("it asks for nothing".into());
    }
    Ok(needs)
}

/// The tests that `inventory.tsv` gives as evidence and `needs` lacks: nobody has to enter a test
/// in both.
pub fn from_inventory(needs: &[Need], inventory: &[Row]) -> Vec<Need> {
    let known: BTreeSet<&Id> = needs.iter().map(|n| &n.id).collect();
    let tests: BTreeSet<&String> = inventory.iter().flat_map(|row| &row.evidence).collect();
    let ids = tests.into_iter().filter(|t| *t != SWEEP);
    ids.map(|test| id(SUITE, test))
        .filter(|id| !known.contains(id))
        .map(|id| Need {
            capability: "commands".into(),
            kind: Kind::Live,
            id,
            outcome: OK.into(),
            on: On::Linux,
        })
        .collect()
}

/// Read one log. Its name says what wrote it.
pub fn log(file: &str, text: &str) -> Result<Ran, String> {
    let ran = match file.rsplit_once('.') {
        Some((_, "txt")) => cargo(text),
        Some((_, "jsonl")) => models(text),
        Some((name, "tap")) => tap(name, text),
        Some((_, "tsv")) => lines(text),
        _ => Err("no log has a name like that".into()),
    };
    let ran = ran.map_err(|why| format!("{file}: {why}"))?;
    if ran.is_empty() {
        return Err(format!("{file}: nothing ran"));
    }
    for (id, result) in &ran {
        let source = id.source.as_str();
        // A summary cannot stand in for the test program's own account of a run.
        let suffix = if source.ends_with(".spock") {
            ".jsonl"
        } else if source.ends_with(".mjs") {
            ".tap"
        } else if PROVERS.contains(&source) || matches!(source, "tool" | "rehearsal") || chart(id) {
            ".tsv"
        } else {
            ".txt"
        };
        if !file.ends_with(suffix) {
            return Err(format!("{file}: wrong kind of log for {id}"));
        }
        if let Outcome::As(outcome) = result
            && shows(id, outcome).is_none()
        {
            return Err(format!("{file}: {id}: unexpected result {outcome}"));
        }
    }
    Ok(ran)
}

/// The output of `cargo test` from log-tests.sh or doc-tests.sh, with the names of the programs. The tests are counted, so that a log which breaks off is not taken for a whole one.
fn cargo(text: &str) -> Result<Ran, String> {
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("it breaks off in a line".into());
    }
    let mut ran: Ran = Vec::new();
    let mut program = None;
    let mut waiting = false;
    let mut began = false;
    let mut docs = BTreeSet::new();
    // How many tests the program has still to report, from its first line to its last.
    let mut left: Option<usize> = None;
    let mut begin = 0;
    let mut failures = false;
    // A test whose result is not behind its name: something else was printed between the two.
    let mut parted: Option<String> = None;
    for line in text.lines() {
        let line = plain(line);
        if failures && !line.starts_with("test result: ") {
            continue;
        }
        if let Some(rest) = line.trim_start().strip_prefix("Running ") {
            if left.is_some() || waiting {
                return Err("another program began before the last tests ended".into());
            }
            program = Some(executable(rest).ok_or("invalid cargo heading")?);
            waiting = true;
        } else if let Some(name) = line.trim_start().strip_prefix("Doc-tests ") {
            if left.is_some() || waiting {
                return Err("examples began before the last tests ended".into());
            }
            if !identifier(name) || !docs.insert(name.to_owned()) {
                return Err("bad or repeated doc heading".into());
            }
            program = Some(format!("{EXAMPLES}{name}"));
            waiting = true;
        } else if let Some(count) = line
            .strip_prefix("running ")
            .and_then(|l| l.strip_suffix(" tests").or(l.strip_suffix(" test")))
            .and_then(|n| n.parse().ok())
        {
            if left.is_some() {
                return Err(format!("{line:?} before the last tests ended"));
            }
            if program.is_none() {
                return Err("cargo does not say what it runs".into());
            }
            began = true;
            waiting = false;
            begin = ran.len();
            left = Some(count);
        } else if line.starts_with("test result: ") || line == "failures:" {
            // After "failures:" comes what the tests that failed have printed: anything at all.
            if left != Some(0) {
                return Err(format!("the tests before {line:?} are not all there"));
            }
            failures = line == "failures:";
            if failures {
                let failed = |(_, o): &(Id, Outcome)| matches!(o, Outcome::Failed(_));
                if !ran[begin..].iter().any(failed) {
                    return Err("failures without a failed test".into());
                }
            } else {
                finished(&line, &ran[begin..])?;
                left = None;
                // Only rustdoc can report several batches under a single heading.
                program = program.filter(|p| p.starts_with(EXAMPLES));
            }
        } else if let Some(name) = slow(&line) {
            if !matches!(left, Some(1..)) {
                return Err("slow notice outside a test".into());
            }
            let program = program.as_ref().ok_or("slow test without a name")?;
            ran.push((id(program, name), Outcome::Slow));
        } else if let Some(left @ 1..) = &mut left {
            // `test NAME ... ` and its result are printed one after the other, and what another
            // test prints itself may get between them.
            let (name, outcome) = match line.strip_prefix("test ").and_then(named) {
                Some(_) if parted.is_some() => {
                    return Err("the preceding results are not all there".into());
                }
                Some((name, result)) => match outcome(result) {
                    Some(outcome) => (name.to_owned(), outcome),
                    None => {
                        parted = Some(name.to_owned());
                        continue;
                    }
                },
                None => match (outcome(&line), parted.take()) {
                    (Some(outcome), Some(name)) => (name, outcome),
                    (_, still) => {
                        parted = still;
                        continue;
                    }
                },
            };
            *left -= 1;
            let program = program.as_ref().ok_or("cargo does not say what it runs")?;
            ran.push((id(program, &name), outcome));
        } else if line.strip_prefix("test ").and_then(named).is_some() {
            return Err(format!("extra result {line:?}"));
        } else if left.is_none() && !line.is_empty() && (waiting || began) {
            let docs = program.as_ref().is_some_and(|p| p.starts_with(EXAMPLES));
            if waiting || !docs || !doc_times(&line) {
                return Err(format!("unexpected output outside tests: {line:?}"));
            }
            program = None;
        }
    }
    if waiting {
        return Err("heading without tests".into());
    }
    match left {
        Some(_) => Err("it breaks off before the last test".into()),
        None => numbered(ran),
    }
}

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The title and executable belong to the same integration test. The same binary can
/// appear more than once, for example to run one long comparison separately.
fn executable(heading: &str) -> Option<String> {
    let (what, path) = heading.strip_suffix(')')?.rsplit_once(" (")?;
    let (_, leaf) = path.rsplit_once('/')?;
    let (name, hash) = leaf.rsplit_once('-')?;
    if !identifier(name) || hash.is_empty() || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    if let Some(target) = what.strip_prefix("tests/") {
        let target = target
            .strip_suffix("/main.rs")
            .or_else(|| target.strip_suffix(".rs"))?;
        if target.rsplit('/').next()?.replace('-', "_") != name {
            return None;
        }
    } else if !what.starts_with("unittests ") || !what.ends_with(".rs") {
        return None;
    }
    Some(name.to_owned())
}

fn seconds(value: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    value
        .strip_suffix('s')
        .and_then(|v| v.split_once('.'))
        .is_some_and(|(whole, part)| digits(whole) && digits(part))
}

fn doc_times(line: &str) -> bool {
    line.strip_prefix("all doctests ran in ")
        .and_then(|times| times.split_once("; merged doctests compilation took "))
        .is_some_and(|(ran, built)| seconds(ran) && seconds(built))
}

/// The summary ends one invocation. A slow test is counted when its result arrives.
fn finished(line: &str, ran: &[(Id, Outcome)]) -> Result<(), String> {
    let (mut passed, mut failed, mut ignored) = (0, 0, 0);
    let mut seen = BTreeSet::new();
    for (id, result) in ran {
        match result {
            Outcome::As(_) => passed += 1,
            Outcome::Failed(_) => failed += 1,
            Outcome::Ignored(_) => ignored += 1,
            Outcome::Slow => continue,
        }
        if !seen.insert(id) {
            return Err(format!("two results for {id}"));
        }
    }
    for (id, result) in ran {
        if result == &Outcome::Slow && !seen.contains(id) {
            return Err(format!("no result for slow test {id}"));
        }
    }
    let status = if failed == 0 { "ok" } else { "FAILED" };
    let expected =
        format!("test result: {status}. {passed} passed; {failed} failed; {ignored} ignored");
    let tail = line
        .strip_prefix(&expected)
        .and_then(|s| s.strip_prefix("; 0 measured; "))
        .and_then(|s| s.split_once(" filtered out; finished in "));
    if let Some((filtered, time)) = tail
        && filtered.parse::<usize>().is_ok()
        && seconds(time)
    {
        Ok(())
    } else {
        Err(format!(
            "{line:?} does not match {expected:?} and cargo's totals"
        ))
    }
}

/// `game/src/save.rs - save::Save (line 9) - compile fail` becomes `save::Save - compile fail #1`:
/// the line would change with whatever is written above it. So they are counted, and when one of
/// them is gone, the last number is missing.
fn numbered(mut ran: Ran) -> Result<Ran, String> {
    let mut examples: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let mut positions = BTreeMap::new();
    for (at, (id, _)) in ran.iter().enumerate() {
        let Some(of) = id.source.strip_prefix(EXAMPLES) else {
            continue;
        };
        let parts = || -> Option<(String, usize, String)> {
            let (file, rest) = id.name.split_once(" - ")?;
            let (item, rest) = rest.split_once("(line ")?;
            let (line, what) = rest.split_once(')')?;
            if !matches!(what, "" | " - compile fail")
                || line.starts_with('0')
                || !line.bytes().all(|c| c.is_ascii_digit())
                || item.contains(" #")
            {
                return None;
            }
            let item = if item.is_empty() { of } else { item.trim_end() };
            Some((format!("{item}{what}"), line.parse().ok()?, file.to_owned()))
        };
        let (name, line, file) = parts().ok_or_else(|| format!("no line in {id}"))?;
        // One code block cannot count as two examples by changing its title or kind.
        let root = if of == "tw" { "runner" } else { of };
        if !file.starts_with(&format!("{root}/src/"))
            || !file.ends_with(".rs")
            || file.split('/').any(|c| matches!(c, "" | "." | ".."))
        {
            return Err(format!("wrong source for {id}"));
        }
        let position = (file.clone(), line);
        if let Some(first) = positions.insert(position, name.clone())
            && first != name
        {
            return Err(format!("{file}:{line} labels both {first} and {name}"));
        }
        let key = (id.source.clone(), name, line, file);
        examples.entry(key).or_default().push(at);
    }
    let mut before: BTreeMap<(String, String), usize> = BTreeMap::new();
    for ((source, name, _, _), indices) in examples {
        let numbered = format!("{name} #");
        let count = before.entry((source, name)).or_default();
        *count += 1;
        let mut ended = false;
        for at in indices {
            let (id, result) = &mut ran[at];
            if *result != Outcome::Slow {
                if ended {
                    return Err(format!("two results for {id}"));
                }
                ended = true;
            }
            id.name = format!("{numbered}{count}");
        }
    }
    Ok(ran)
}

/// The test that `test NAME has been running for over 60 seconds` is about.
fn slow(line: &str) -> Option<&str> {
    line.strip_prefix("test ")?.strip_suffix(OVER_A_MINUTE)
}

/// `NAME ... RESULT`, but not `NAME has been running for over 60 seconds`.
fn named(line: &str) -> Option<(&str, &str)> {
    let (name, result) = line.split_once(" ... ")?;
    Some((name.strip_suffix(" - should panic").unwrap_or(name), result))
}

/// The result of a test, if this is one.
fn outcome(result: &str) -> Option<Outcome> {
    match result.split_once(", ").unwrap_or((result, NO_REASON)) {
        ("ok", _) if result == OK => Some(Outcome::As(OK.into())),
        ("ignored", why) => Some(Outcome::Ignored(why.into())),
        (failed, _) if failed.starts_with("FAILED") => Some(Outcome::Failed(result.into())),
        _ => None,
    }
}

/// Without the terminal's colours.
fn plain(line: &str) -> String {
    let mut parts = line.split("\x1b[");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').map_or("", |(_, text)| text)
    })
}

/// `spock check --json` from log-models.sh: a model in each line, and how spock ended. Spock compares each
/// with the `expect` in the spec; the list then compares that with what it was when somebody last looked.
fn models(text: &str) -> Result<Ran, String> {
    let text = text.strip_suffix('\n').ok_or("it breaks off in a line")?;
    let (body, last) = text.rsplit_once('\n').unwrap_or(("", text));
    let missing = "it does not say at the end how spock ended";
    let last = crate::reported::value(last).map_err(|why| format!("{missing}: {why}"))?;
    let ended = i32::try_from(last["ended"].as_i64().ok_or(missing)?).map_err(|_| missing)?;
    if last.as_object().is_none_or(|o| o.len() != 1) {
        return Err("extra fields beside the spock exit".into());
    }
    let model = |report: &Value| {
        let missing = || format!("no report of a model: {}", short(&report.to_string()));
        let id = id(
            report["spec"].as_str().ok_or_else(missing)?,
            report["model"].as_str().ok_or_else(missing)?,
        );
        let expected = report["expected"].as_str().ok_or_else(missing)?;
        let passed = report["passed"].as_bool().ok_or_else(missing)?;
        let found = spock::model_outcome(report).map_err(|why| format!("{id}: {why}"))?;
        let outcome = if passed {
            Outcome::As(found)
        } else {
            Outcome::Failed(format!("{found}, and the spec expects {expected}"))
        };
        Ok((id, outcome))
    };
    let reports = spock::reports(body, Some(ended))?;
    if reports.iter().any(|report| report.get("ended").is_some()) {
        return Err("spock exit in a report".into());
    }
    reports.iter().map(model).collect()
}

fn short(line: &str) -> String {
    line.chars().take(200).collect()
}

/// `node --test --test-reporter=tap`. The log has the name of the file with the tests.
fn tap(source: &str, text: &str) -> Result<Ran, String> {
    let mut ran = Vec::new();
    let mut lines = text.lines();
    if lines.next() != Some("TAP version 13") {
        return Err("missing TAP header".into());
    }
    let (mut passed, mut failed, mut skipped, mut todo) = (0, 0, 0, 0);
    let mut plan = None;
    let mut ordered = true;
    for line in lines.by_ref() {
        if let Some(count) = line.strip_prefix("1..") {
            plan = count.parse::<usize>().ok();
            break;
        }
        if line.starts_with("Bail out!") {
            return Err(line.into());
        }
        let (good, rest) = match (line.strip_prefix("ok "), line.strip_prefix("not ok ")) {
            (Some(rest), _) => (true, rest),
            (_, Some(rest)) => (false, rest),
            _ => continue,
        };
        let (number, name) = rest.split_once(" - ").ok_or(format!("no name: {line:?}"))?;
        ordered &= number.parse::<usize>().ok() == Some(ran.len() + 1);
        let reason = |why: &str| match why.trim() {
            "" => Outcome::Ignored(NO_REASON.into()),
            why => Outcome::Ignored(why.into()),
        };
        let (name, result) = if let Some((name, why)) = name.split_once(" # SKIP") {
            skipped += 1;
            (name, reason(why))
        } else if let Some((name, why)) = name.split_once(" # TODO") {
            todo += 1;
            (name, reason(why))
        } else if good {
            passed += 1;
            (name, Outcome::As(OK.into()))
        } else {
            failed += 1;
            (name, Outcome::Failed("failed".into()))
        };
        ran.push((id(source, name), result));
    }
    if plan != Some(ran.len()) {
        return Err(format!("{} tests, and a plan of {plan:?}", ran.len()));
    }
    if !ordered {
        return Err("wrong TAP number".into());
    }
    for (name, count) in [
        ("tests", ran.len()),
        ("suites", 0),
        ("pass", passed),
        ("fail", failed),
        ("cancelled", 0),
        ("skipped", skipped),
        ("todo", todo),
    ] {
        let expected = format!("# {name} {count}");
        if lines.next() != Some(expected.as_str()) {
            return Err(format!("expected {expected} in TAP totals"));
        }
    }
    if lines.any(|line| !line.is_empty() && !line.starts_with("# duration_ms ")) {
        return Err("more after TAP totals".into());
    }
    Ok(ran)
}

/// Lines of source, name and outcome, from a script that has looked at the outcome itself.
fn lines(text: &str) -> Result<Ran, String> {
    let line = |line: &str| {
        let [source, name, outcome] = cells(line).map_err(|why| format!("{line:?}: {why}"))?;
        Ok((id(source, name), Outcome::As(outcome.to_owned())))
    };
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("it breaks off in a line".into());
    }
    text.lines().map(line).collect()
}

/// The same host can make a number of separate reports for one commit.
pub fn read_all(folders: &[PathBuf], commit: &str) -> Result<Vec<(On, Ran)>, String> {
    let mut places = BTreeSet::new();
    let mut books = BTreeSet::new();
    let mut all = Vec::new();
    for dir in folders {
        let path = dir.canonicalize().map_err(|why| why.to_string())?;
        if !places.insert(path) {
            return Err(format!("{}: same folder twice", dir.display()));
        }
        all.push(read_folder(dir, commit, &mut books)?);
    }
    Ok(all)
}

/// Every log in `folder`, which must be about `commit`, and the system that they are from.
pub fn folder(folder: &Path, commit: &str) -> Result<(On, Ran), String> {
    read_folder(folder, commit, &mut BTreeSet::new())
}

fn read_folder(
    folder: &Path,
    commit: &str,
    books: &mut BTreeSet<(On, String)>,
) -> Result<(On, Ran), String> {
    let read =
        |path: &Path| fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()));
    let about = read(&folder.join(COMMIT))?;
    if about.trim() != commit {
        return Err(format!(
            "{} is about {}, and this checkout is {commit}",
            folder.display(),
            about.trim()
        ));
    }
    let host = read(&folder.join(SYSTEM))?;
    let mut names = host.lines();
    let system = On::parse(names.next().unwrap_or_default())
        .map_err(|why| format!("{}: {why}", folder.display()))?;
    if system == On::Any || names.next().is_some() {
        return Err(format!("{}: expected one named system", folder.display()));
    }
    let mut ran = Vec::new();
    let mut versions = BTreeSet::new();
    let mut suite = None;
    let entries = fs::read_dir(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    for entry in entries {
        let path = entry.map_err(|why| why.to_string())?.path();
        let name = path.file_name().unwrap().to_string_lossy();
        // What the properties, behavioral observations, and timing report say is another matter.
        if ![COMMIT, SYSTEM, timing::REPORT].contains(&&*name)
            && ![properties::LOG, properties::REQUESTS, properties::COMPLETE].contains(&&*name)
            && ![
                crate::inventory::behavior::LOG,
                crate::inventory::behavior::COMPLETE,
            ]
            .contains(&&*name)
        {
            let observed = log(&name, &read(&path)?)?;
            if observed.iter().any(|(id, _)| id.source == SUITE) && suite.replace(path).is_some() {
                return Err(format!("{}: two suite logs in one job", folder.display()));
            }
            let mut here = BTreeSet::new();
            for (id, _) in &observed {
                if id.source == "tool" && !versions.insert(id.name.clone()) {
                    return Err(format!("two versions of {} in one job", id.name));
                }
                // Rustdoc can emit several batches but each crate has a single
                // ordinal series on each platform. A second log starts at #1 again.
                if let Some(of) = id.source.strip_prefix(EXAMPLES)
                    && here.insert(of.to_owned())
                    && !books.insert((system, of.to_owned()))
                {
                    return Err(format!("more than one log for {of} on {system}"));
                }
            }
            ran.extend(observed);
        }
    }
    properties::check_close(folder, commit, system, suite.as_deref())?;
    Ok((system, ran))
}

/// What is missing or wrong in these logs of one commit, for whoever sits at `system`, and a report. What
/// needs the other system may have been shown there: then its logs have to be whole as well. Without them the
/// report names it, and nobody here can say more.
pub fn judge_all(needs: &[Need], runs: &[(On, Ran)], system: On) -> (Vec<String>, String) {
    let of = |on: On| -> Ran {
        let runs = runs.iter().filter(|(from, _)| *from == on);
        runs.flat_map(|(_, ran)| ran.clone()).collect()
    };
    let (mut problems, mut report) = judge(needs, &of(system), system);
    let there = system.other();
    let not_here: Vec<&Need> = needs.iter().filter(|n| !n.on.includes(system)).collect();
    let title = format!("Not shown here, as this is {system}");
    if runs.iter().any(|(from, _)| *from == there) {
        let (wrong, _) = judge(needs, &of(there), there);
        let wrong: Vec<String> = wrong.iter().map(|w| format!("on {there}: {w}")).collect();
        let shown = match wrong.len() {
            0 => format!("includes the logs from {there} of the same commit"),
            n => format!("and of the run on {there} of the same commit {n} are missing or wrong"),
        };
        writeln!(
            report,
            "\n{title}: {} of the list; {shown}.\n",
            not_here.len()
        )
        .unwrap();
        for problem in &wrong {
            writeln!(report, "- {problem}").unwrap();
        }
        problems.extend(wrong);
    } else if !not_here.is_empty() {
        let mut names: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for need in not_here {
            let of_it = names.entry(&need.id.source).or_default();
            of_it.push(&need.id.name);
        }
        writeln!(report, "\n{title}, and the logs of {there} are not here:\n").unwrap();
        writeln!(report, "{}", by_source(&names).join("\n")).unwrap();
    }
    (problems, report)
}

/// A line for each source, with the names if they are not too many.
fn by_source(names: &BTreeMap<&str, Vec<&str>>) -> Vec<String> {
    let line = |(source, names): (&&str, &Vec<&str>)| match names.len() {
        1..=20 => format!("- {source}: `{}`", names.join("`, `")),
        n => format!("- {source}: {n}"),
    };
    names.iter().map(line).collect()
}

/// What is missing or wrong in the logs of one system, a line for each, and nothing when they are whole; and
/// a report in Markdown of what there is.
fn judge(needs: &[Need], ran: &Ran, system: On) -> (Vec<String>, String) {
    let mut found: BTreeMap<&Id, Vec<&Outcome>> = BTreeMap::new();
    for (id, outcome) in ran {
        found.entry(id).or_default().push(outcome);
    }
    let sources: BTreeSet<&str> = ran.iter().map(|(id, _)| id.source.as_str()).collect();
    let mut problems = Vec::new();
    let mut absent: BTreeMap<&str, usize> = BTreeMap::new();
    let mut shown: BTreeMap<&str, BTreeMap<Kind, usize>> = BTreeMap::new();
    let mut tools = Vec::new();
    if system == On::Macos {
        for id in found.keys() {
            if PROVERS.contains(&id.source.as_str()) {
                problems.push(format!("{id} runs on linux only"));
            }
        }
    }
    for need in needs.iter().filter(|need| need.on.includes(system)) {
        if !sources.contains(need.id.source.as_str()) {
            *absent.entry(&need.id.source).or_default() += 1;
        } else if let Some(problem) = wrong(need, found.get(&need.id)) {
            problems.push(format!("{}: {}: {problem}", need.capability, need.id));
        } else if need.kind == Kind::Tool {
            tools.push(format!("{} {}", need.id.name, need.outcome));
        } else {
            let counts = shown.entry(&need.capability).or_default();
            *counts.entry(need.kind).or_default() += 1;
        }
    }
    for (source, wanted) in absent {
        problems.push(format!(
            "{source}: nothing of it ran, and {wanted} of it must"
        ));
    }
    // Whatever fails is wrong, whether somebody asked for it or not.
    let here = needs.iter().filter(|n| n.on.includes(system));
    let asked: BTreeSet<&Id> = here.map(|n| &n.id).collect();
    let mut more: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, outcomes) in found.iter().filter(|(id, _)| !asked.contains(*id)) {
        let mut good = false;
        for outcome in outcomes {
            match outcome {
                Outcome::Failed(why) => problems.push(format!("{id}: {why}")),
                Outcome::As(_) if good && id.source != "tool" => {
                    problems.push(format!("{id}: reported more than once"));
                }
                Outcome::As(_) => {
                    good = true;
                    more.entry(&id.source).or_default().push(&id.name);
                }
                Outcome::Ignored(_) | Outcome::Slow => {}
            }
        }
    }

    let mut report = String::from(
        "| | models | proofs | refused | traces | live tests |\n|---|---|---|---|---|---|\n",
    );
    for (capability, counts) in &shown {
        let count = |kind| counts.get(&kind).copied().unwrap_or(0);
        let kinds = [
            Kind::Model,
            Kind::Proof,
            Kind::Refused,
            Kind::Trace,
            Kind::Live,
        ];
        let counts = kinds.map(|kind| count(kind).to_string()).join(" | ");
        writeln!(report, "| {capability} | {counts} |").unwrap();
    }
    report += "\nA model says nothing of the programs. A proof is about the Rust code itself, for \
               every input. What is refused does not compile. A trace compares steps of the real \
               programs with a model. A live test runs them with expectations of its own.\n";
    writeln!(report, "\nThe model checkers: {}.", tools.join(", ")).unwrap();
    let mut list = |title: &str, items: &[String]| {
        writeln!(report, "\n{title}").unwrap();
        if !items.is_empty() {
            writeln!(report, "\n{}", items.join("\n")).unwrap();
        }
    };
    let more = by_source(&more);
    let wrong: Vec<String> = problems.iter().map(|p| format!("- {p}")).collect();
    // The other system, generated inputs, timing and rehearsal can still fail.
    if !wrong.is_empty() {
        list("Missing or wrong in these logs:", &wrong);
    }
    if !more.is_empty() {
        list("Also ran, and nothing asks for them:", &more);
    }
    (problems, report)
}

/// Read `slow.tsv`: the tests that may take more than a minute, and why each does.
pub fn may_be_slow(text: &str) -> Result<BTreeMap<Id, String>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(SLOW_COLUMNS) {
        return Err(format!("the first line is not {SLOW_COLUMNS:?}"));
    }
    let mut slow = BTreeMap::new();
    for line in lines {
        let [source, name, why] = cells(line).map_err(|why| format!("{line:?}: {why}"))?;
        if slow.insert(id(source, name), why.to_owned()).is_some() {
            return Err(format!("{source} {name} is there twice"));
        }
    }
    Ok(slow)
}

/// The tests that took more than a minute and are not among those that may.
pub fn too_slow(may_be: &BTreeMap<Id, String>, ran: &Ran) -> Vec<String> {
    let slow = ran.iter().filter(|(_, outcome)| *outcome == Outcome::Slow);
    let slow: BTreeSet<&Id> = slow.map(|(id, _)| id).collect();
    slow.into_iter()
        .filter(|id| !may_be.contains_key(id))
        .map(|id| format!("{id}: took more than a minute"))
        .collect()
}

/// Why this is not the evidence that `need` asks for. A test may be ignored in one run when
/// another runs it.
fn wrong(need: &Need, outcomes: Option<&Vec<&Outcome>>) -> Option<String> {
    let Some(outcomes) = outcomes else {
        return Some("did not run".into());
    };
    let mut ignored = None;
    let mut good = false;
    for outcome in outcomes {
        match outcome {
            Outcome::As(found) if *found == need.outcome => {
                // A tool version is recorded by every job that uses it. Only a completed
                // result counts here: another job may have ignored the same test.
                if good && need.id.source != "tool" {
                    return Some("reported more than once".into());
                }
                good = true;
            }
            Outcome::As(found) => return Some(format!("{found}, and must be {}", need.outcome)),
            Outcome::Failed(why) => return Some(why.clone()),
            Outcome::Ignored(why) => ignored = Some(format!("was ignored: {why}")),
            Outcome::Slow => {}
        }
    }
    if good {
        None
    } else {
        Some(ignored.unwrap_or_else(|| "did not end".into()))
    }
}
