//! Independent behavioral observations for non-command rows of `inventory.tsv`.
//!
//! Commands are already verified through `shows_commands` / `shows_paired_commands`.
//! Non-command registrations (special procedures, scripted program triggers, script
//! words, zone resets, timers, loop phases, input/menu/client/save/operator rows)
//! record the concrete registration reached, the triggering action, and the
//! consequential result independently observed in patched C++ and Rust.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{COMMAND, Coverage, Row, updating};
use crate::evidence::rehearsal::digest;
use crate::repo;

pub const COLUMNS: &str = "kind\tname\ttest\tregistration\ttrigger\tcpp_result\trust_result";
pub const ABSENT: &str = "-";
pub const LOG: &str = "observations.tsv";
pub const COMPLETE: &str = "observations.complete";

/// One behavioral observation emitted by a conformance test.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Observation {
    pub kind: String,
    pub name: String,
    pub test: String,
    pub registration: String,
    pub trigger: String,
    pub cpp_result: String,
    pub rust_result: String,
}

impl Observation {
    /// An observation where both patched C++ and Rust were independently run in the same test.
    pub fn paired(
        kind: impl Into<String>,
        name: impl Into<String>,
        test: impl Into<String>,
        registration: impl Into<String>,
        trigger: impl Into<String>,
        cpp_result: impl Into<String>,
        rust_result: impl Into<String>,
    ) -> Observation {
        Observation {
            kind: kind.into(),
            name: name.into(),
            test: test.into(),
            registration: registration.into(),
            trigger: trigger.into(),
            cpp_result: clean(cpp_result.into()),
            rust_result: clean(rust_result.into()),
        }
    }

    /// An observation from a test that only exercises patched C++.
    pub fn cpp_only(
        kind: impl Into<String>,
        name: impl Into<String>,
        test: impl Into<String>,
        registration: impl Into<String>,
        trigger: impl Into<String>,
        cpp_result: impl Into<String>,
    ) -> Observation {
        Observation {
            kind: kind.into(),
            name: name.into(),
            test: test.into(),
            registration: registration.into(),
            trigger: trigger.into(),
            cpp_result: clean(cpp_result.into()),
            rust_result: ABSENT.to_owned(),
        }
    }

    /// An observation from a test that only exercises Rust.
    pub fn rust_only(
        kind: impl Into<String>,
        name: impl Into<String>,
        test: impl Into<String>,
        registration: impl Into<String>,
        trigger: impl Into<String>,
        rust_result: impl Into<String>,
    ) -> Observation {
        Observation {
            kind: kind.into(),
            name: name.into(),
            test: test.into(),
            registration: registration.into(),
            trigger: trigger.into(),
            cpp_result: ABSENT.to_owned(),
            rust_result: clean(rust_result.into()),
        }
    }

    pub fn key(&self) -> String {
        format!("{} {}", self.kind, self.name)
    }

    pub fn has_cpp(&self) -> bool {
        !self.cpp_result.is_empty() && self.cpp_result != ABSENT
    }

    pub fn has_rust(&self) -> bool {
        !self.rust_result.is_empty() && self.rust_result != ABSENT
    }

    pub fn line(&self) -> String {
        [
            self.kind.as_str(),
            self.name.as_str(),
            self.test.as_str(),
            self.registration.as_str(),
            self.trigger.as_str(),
            self.cpp_result.as_str(),
            self.rust_result.as_str(),
        ]
        .join("\t")
    }

    fn parse(line: &str) -> Result<Observation, String> {
        let cells: Vec<&str> = line.split('\t').collect();
        let [
            kind,
            name,
            test,
            registration,
            trigger,
            cpp_result,
            rust_result,
        ] = &cells[..]
        else {
            return Err(format!("expected 7 columns, found {}", cells.len()));
        };
        if cells.iter().any(|c| c.is_empty() || c.trim() != *c) {
            return Err("empty cell or surrounding whitespace".into());
        }
        Ok(Observation {
            kind: (*kind).to_owned(),
            name: (*name).to_owned(),
            test: (*test).to_owned(),
            registration: (*registration).to_owned(),
            trigger: (*trigger).to_owned(),
            cpp_result: (*cpp_result).to_owned(),
            rust_result: (*rust_result).to_owned(),
        })
    }
}

fn clean(value: String) -> String {
    value.replace(['\t', '\r', '\n'], " ").trim().to_owned()
}

pub fn path() -> PathBuf {
    repo().join("conformance/observations.tsv")
}

pub fn parse(text: &str) -> Result<Vec<Observation>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(COLUMNS) {
        return Err(format!("first line must be {COLUMNS:?}"));
    }
    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let obs = Observation::parse(line).map_err(|why| format!("line {}: {why}", i + 2))?;
        out.push(obs);
    }
    Ok(out)
}

/// Parse raw append-only journal lines (no header) written by `OBSERVATIONS_LOG`.
pub fn parse_journal(text: &str) -> Result<Vec<Observation>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let obs = Observation::parse(line).map_err(|why| format!("line {}: {why}", i + 1))?;
        out.push(obs);
    }
    Ok(out)
}

pub fn format(observations: &[Observation]) -> String {
    let mut sorted = observations.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut text = String::from(COLUMNS);
    text.push('\n');
    for obs in sorted {
        text.push_str(&obs.line());
        text.push('\n');
    }
    text
}

/// Committed baseline of non-command observations verified against the suite.
pub fn committed() -> Vec<Observation> {
    let file = path();
    let text = fs::read_to_string(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
    parse(&text).unwrap_or_else(|why| panic!("{}: {why}", file.display()))
}

/// Read the sealed runtime observation journal from a CI log folder, if that folder ran the suite.
///
/// # Errors
/// Returns an error if the seal is missing, malformed, or does not match `commit`, `system`, or
/// the SHA-256 digest of `observations.tsv`.
pub fn read_folder(
    folder: &Path,
    expected_commit: &str,
    system: &str,
) -> Result<Vec<Observation>, String> {
    let obs_path = folder.join("observations.tsv");
    let seal_path = folder.join("observations.complete");
    if !obs_path.exists() && !seal_path.exists() {
        return Ok(Vec::new());
    }
    let seal =
        fs::read_to_string(&seal_path).map_err(|why| format!("{}: {why}", seal_path.display()))?;
    let lines: Vec<&str> = seal.lines().collect();
    let [commit, sys, count_str, expected_digest] = &lines[..] else {
        return Err(format!("{}: invalid observation seal", seal_path.display()));
    };
    if *commit != expected_commit {
        return Err(format!(
            "{}: observation seal commit {commit} does not match {expected_commit}",
            seal_path.display()
        ));
    }
    if *sys != system {
        return Err(format!(
            "{}: observation seal system {sys} does not match {system}",
            seal_path.display()
        ));
    }
    let expected_count: usize = count_str
        .parse()
        .map_err(|why| format!("{}: invalid count: {why}", seal_path.display()))?;
    let text =
        fs::read_to_string(&obs_path).map_err(|why| format!("{}: {why}", obs_path.display()))?;
    let actual_digest = if text.is_empty() {
        "empty".to_owned()
    } else {
        digest(&obs_path).map_err(|why| format!("{}: {why}", obs_path.display()))?
    };
    if actual_digest != *expected_digest {
        return Err(format!(
            "{}: digest {actual_digest} does not match seal {expected_digest}",
            obs_path.display()
        ));
    }
    let obs = parse_journal(&text).map_err(|why| format!("{}: {why}", obs_path.display()))?;
    if obs.len() != expected_count {
        return Err(format!(
            "{}: found {} observations, seal recorded {expected_count}",
            obs_path.display(),
            obs.len()
        ));
    }
    Ok(obs)
}

static UPDATE_LOCK: Mutex<()> = Mutex::new(());

/// Called by a conformance test after independently observing patched C++ and/or Rust behaviors.
///
/// Validates every observation, confirms that every committed observation attributed to `test`
/// was actually reproduced in this run (or updates `conformance/observations.tsv` when
/// `INVENTORY_UPDATE=1`), and appends the live observations to `$OBSERVATIONS_LOG` when set.
pub fn shows_behaviors(test: &str, observations: &[Observation]) {
    assert!(!observations.is_empty(), "{test}: reported no observations");
    let rows = super::list();
    let coverage: BTreeMap<(String, String), Coverage> = rows
        .iter()
        .map(|r| ((r.kind.clone(), r.name.clone()), r.coverage))
        .collect();
    for obs in observations {
        assert_eq!(
            obs.test,
            test,
            "observation for {} attributed to {}, expected {test}",
            obs.key(),
            obs.test
        );
        assert_ne!(
            obs.kind, COMMAND,
            "{test}: commands use shows_commands / shows_paired_commands, not shows_behaviors"
        );
        assert!(
            !obs.registration.is_empty() && obs.registration != ABSENT,
            "{test} ({}): missing registration",
            obs.key()
        );
        assert!(
            !obs.trigger.is_empty() && obs.trigger != ABSENT,
            "{test} ({}): missing trigger",
            obs.key()
        );
        assert!(
            obs.has_cpp() || obs.has_rust(),
            "{test} ({}): neither C++ nor Rust result was observed",
            obs.key()
        );
        let changed = coverage
            .get(&(obs.kind.clone(), obs.name.clone()))
            .is_some_and(|c| *c == Coverage::Changed);
        if obs.has_cpp() && obs.has_rust() && !changed {
            assert_eq!(
                obs.cpp_result,
                obs.rust_result,
                "{test} ({}): C++ and Rust observed different results",
                obs.key()
            );
        }
    }

    if let Some(log_path) = crate::asked::Asked::ObservationsLog.path() {
        let mut buf = String::new();
        for obs in observations {
            buf.push_str(&obs.line());
            buf.push('\n');
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .unwrap_or_else(|why| panic!("open {}: {why}", log_path.display()));
        file.write_all(buf.as_bytes()).unwrap();
    }

    if updating() {
        let _guard = UPDATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let file = path();
        let mut all = if file.exists() {
            let text = fs::read_to_string(&file).unwrap();
            parse(&text).unwrap()
        } else {
            Vec::new()
        };
        all.retain(|obs| obs.test != test);
        all.extend(observations.iter().cloned());
        fs::write(&file, format(&all)).unwrap();
        return;
    }

    if path().exists() {
        let expected = committed();
        let mut live_by_key: BTreeMap<(&str, &str), Vec<&Observation>> = BTreeMap::new();
        for obs in observations {
            live_by_key
                .entry((obs.kind.as_str(), obs.name.as_str()))
                .or_default()
                .push(obs);
        }
        for want in expected.iter().filter(|obs| obs.test == test) {
            let Some(seen) = live_by_key.get(&(want.kind.as_str(), want.name.as_str())) else {
                panic!(
                    "observations.tsv names {test} for {}, which was not observed in this run",
                    want.key()
                );
            };
            let matched = seen
                .iter()
                .any(|obs| obs.has_cpp() >= want.has_cpp() && obs.has_rust() >= want.has_rust());
            assert!(
                matched,
                "observations.tsv names {test} for {} with C++={} Rust={}, but this run did not observe those sides",
                want.key(),
                want.has_cpp(),
                want.has_rust()
            );
        }
    }
}

/// Verify that every Rust/Changed non-command row in `rows` has valid, independent patched-C++ and
/// Rust observations from at least one test listed in `row.evidence`.
///
/// - `allowed_tests`: when `Some`, restricts observations to tests verified in source to call
///   `shows_behaviors` (used by `inventory::the_list_is_what_the_server_has`).
/// - `passed_tests`: when `Some`, restricts observations to tests that actually passed on Linux
///   in the CI logs (used by `evidence --rehearsal`).
pub fn check_rows(
    rows: &[Row],
    observations: &[Observation],
    allowed_tests: Option<&BTreeSet<String>>,
    passed_tests: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let mut by_key: BTreeMap<(&str, &str), Vec<&Observation>> = BTreeMap::new();
    for obs in observations {
        by_key
            .entry((obs.kind.as_str(), obs.name.as_str()))
            .or_default()
            .push(obs);
    }

    let mut problems = Vec::new();
    for row in rows {
        if row.kind == COMMAND || !matches!(row.coverage, Coverage::Rust | Coverage::Changed) {
            continue;
        }
        let cited: BTreeSet<&str> = row.evidence.iter().map(String::as_str).collect();
        let all_for_row = by_key
            .get(&(row.kind.as_str(), row.name.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let relevant: Vec<&Observation> = all_for_row
            .iter()
            .copied()
            .filter(|obs| cited.contains(obs.test.as_str()))
            .filter(|obs| allowed_tests.is_none_or(|set| set.contains(&obs.test)))
            .filter(|obs| passed_tests.is_none_or(|set| set.contains(&obs.test)))
            .collect();

        if relevant.is_empty() {
            problems.push(format!(
                "{}: missing independent C++/Rust behavioral observation from cited evidence {:?}",
                row.key(),
                row.evidence
            ));
            continue;
        }

        let mut cpp_results: BTreeSet<&str> = BTreeSet::new();
        let mut rust_results: BTreeSet<&str> = BTreeSet::new();
        let mut row_failed = false;

        for obs in &relevant {
            if obs.registration.is_empty() || obs.registration == ABSENT {
                problems.push(format!(
                    "{}: observation from {} is missing registration",
                    row.key(),
                    obs.test
                ));
                row_failed = true;
                continue;
            }
            if obs.trigger.is_empty() || obs.trigger == ABSENT {
                problems.push(format!(
                    "{}: observation from {} is missing trigger",
                    row.key(),
                    obs.test
                ));
                row_failed = true;
                continue;
            }
            if obs.has_cpp()
                && obs.has_rust()
                && row.coverage == Coverage::Rust
                && obs.cpp_result != obs.rust_result
            {
                problems.push(format!(
                    "{}: mismatched observed result in {}: C++ observed {:?}, Rust observed {:?}",
                    row.key(),
                    obs.test,
                    obs.cpp_result,
                    obs.rust_result
                ));
                row_failed = true;
                continue;
            }
            if obs.has_cpp() {
                cpp_results.insert(obs.cpp_result.as_str());
            }
            if obs.has_rust() {
                rust_results.insert(obs.rust_result.as_str());
            }
        }

        if row_failed {
            continue;
        }

        match (cpp_results.is_empty(), rust_results.is_empty()) {
            (true, true) => {
                problems.push(format!(
                    "{}: observation from {:?} recorded neither C++ nor Rust result",
                    row.key(),
                    row.evidence
                ));
            }
            (true, false) => {
                problems.push(format!(
                    "{}: one-sided observation (missing patched C++ result)",
                    row.key()
                ));
            }
            (false, true) => {
                problems.push(format!(
                    "{}: one-sided observation (missing Rust result)",
                    row.key()
                ));
            }
            (false, false) => {
                if row.coverage == Coverage::Rust && cpp_results.is_disjoint(&rust_results) {
                    problems.push(format!(
                        "{}: mismatched observed result across C++ ({:?}) and Rust ({:?})",
                        row.key(),
                        cpp_results,
                        rust_results
                    ));
                }
            }
        }
    }
    problems
}
