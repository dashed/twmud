//! Additional requirements for a rehearsal of one package. Ordinary CI keeps
//! reporting what it observed on its own system. No publication happens here.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::Path;
use std::process::Command;

use super::timing;
use super::{Kind, Need, On, Outcome, Ran, id, judge_all};
use crate::inventory::behavior::{Observation, check_rows};
use crate::inventory::{Coverage, Row, SWEEP};

/// Read the candidate itself, independently of the records of the play sessions.
///
/// # Errors
/// A file could not be read or its digest could not be obtained.
pub fn digest(file: &Path) -> Result<String, String> {
    let source = File::open(file).map_err(|why| why.to_string())?;
    let what = source.metadata().map_err(|why| why.to_string())?;
    if !what.is_file() || what.len() == 0 {
        return Err("a nonempty file is required".into());
    }
    let mut sha = if cfg!(target_os = "macos") {
        let mut sha = Command::new("shasum");
        sha.args(["-a", "256"]);
        sha
    } else {
        Command::new("sha256sum")
    };
    let output = sha.stdin(source).output().map_err(|why| why.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout);
    let value = text.split_whitespace().next().unwrap_or_default();
    if !output.status.success()
        || value.len() != 64
        || !value.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("could not measure the SHA-256 digest".into());
    }
    Ok(format!("sha256:{value}"))
}

/// Each phase must have run on these exact files. Linux keeps both the candidate
/// and the image it went back to. Archive and registry manifest digests differ.
fn package(folder: &Path, commit: &str, on: On) -> Result<(String, String), String> {
    let read = |file: &str| {
        let path = folder.join(file);
        digest(&path).map_err(|why| format!("{file}: {why}"))
    };
    let launcher = read(&format!("{on}/tw"))?;
    let server = read(&format!("{on}/server"))?;
    if server == launcher {
        return Err("the server and the launcher must differ".into());
    }
    let mut what = format!("{commit} tw={launcher} server={server}");
    let mut reference = String::new();
    if on == On::Linux {
        let image = read("image.tar.zst")?;
        let rollback = read("rollback.tar.zst")?;
        if image == rollback {
            return Err("the candidate and the rollback use the same image".into());
        }
        what += &format!(" image={image} rollback={rollback}");
        let cpp = read("linux/thievesworld")?;
        if cpp == server {
            return Err("the candidate and the rollback use the same server".into());
        }
        if cpp == launcher {
            return Err("the rollback server and the launcher must differ".into());
        }
        reference = format!(" return-tw={launcher} return-server={cpp}");
    }
    Ok((what, reference))
}

/// The same log reader, tool checks and outcome judgements as for an ordinary run.
/// A rehearsal additionally needs the other system, the exercised packages, and a passing
/// timing report bound to the rehearsed Linux binaries (issue #24).
pub fn review(
    folder: &Path,
    commit: &str,
    rows: &[Row],
    needs: &[Need],
    runs: &[(On, Ran)],
    observations: &[Observation],
    timing_report: Option<&str>,
) -> Result<(Vec<String>, String), String> {
    let budgets = timing::default_budgets()?;
    review_with_budgets(
        folder,
        commit,
        rows,
        needs,
        runs,
        observations,
        timing_report,
        &budgets,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn review_with_budgets(
    folder: &Path,
    commit: &str,
    rows: &[Row],
    needs: &[Need],
    runs: &[(On, Ran)],
    observations: &[Observation],
    timing_report: Option<&str>,
    budgets: &[timing::Budget],
) -> Result<(Vec<String>, String), String> {
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("a rehearsal requires a clean commit".into());
    }
    let mut required = needs.to_vec();
    required.extend(super::from_inventory(needs, rows));
    let mut missing = Vec::new();
    if rows.is_empty() || runs.iter().any(|(system, _)| *system == On::Any) {
        return Err("a rehearsal needs the inventory and named systems".into());
    }
    let mut files = String::new();
    let phases: &[(On, &[&str])] = &[
        (
            On::Linux,
            &[
                "launch",
                "replacement",
                "rollback",
                "resume",
                "future",
                "concurrent",
                "crash",
                "reboot",
                "timing",
                "campaign",
                "fresh",
            ],
        ),
        (On::Macos, &["launch", "recording"]),
    ];
    for &(on, phases) in phases {
        if !runs.iter().any(|(system, _)| *system == on) {
            missing.push(format!("no {on} rehearsal"));
        }
        let (what, reference) = package(folder, commit, on)?;
        files += &format!("\n- {on} {what}{reference}");
        for phase in phases {
            let mut outcome = what.clone();
            if *phase == "rollback" {
                outcome += &reference;
            }
            required.push(Need {
                capability: "rehearsal".into(),
                kind: Kind::Live,
                id: id("rehearsal", &format!("{on}/{phase}")),
                outcome,
                on,
            });
        }
    }

    // Only the inventory owns the disposition. A sweep never shows behavior.
    for row in rows {
        let observed = row.evidence.iter().any(|test| test != SWEEP);
        let reason = match row.coverage {
            Coverage::Unobserved | Coverage::Characterized | Coverage::Compared => {
                Some("missing Rust disposition")
            }
            Coverage::Changed | Coverage::Rust if !observed => Some("missing regression"),
            Coverage::Rust | Coverage::Changed | Coverage::Retired => None,
        };
        if let Some(reason) = reason {
            missing.push(format!("{}: {reason}", row.key()));
        }
    }
    let linux_tw = digest(&folder.join("linux/tw")).map_err(|why| format!("linux/tw: {why}"))?;
    let linux_server =
        digest(&folder.join("linux/server")).map_err(|why| format!("linux/server: {why}"))?;
    let (timing_problems, timing_summary) =
        timing::judge(timing_report, budgets, &linux_tw, &linux_server);
    let (mut wrong, report) = judge_all(&required, runs, On::here());
    let passed_linux_suite: BTreeSet<String> = runs
        .iter()
        .filter(|(system, _)| *system == On::Linux)
        .flat_map(|(_, ran)| ran.iter())
        .filter(|(id, outcome)| {
            id.source == "suite" && matches!(outcome, Outcome::As(res) if res == "ok")
        })
        .map(|(id, _)| id.name.clone())
        .collect();
    missing.extend(check_rows(
        rows,
        observations,
        None,
        Some(&passed_linux_suite),
    ));
    wrong.extend(missing);
    wrong.extend(timing_problems);
    Ok((
        wrong,
        format!("{report}\nCandidate files\n{files}\n\n{timing_summary}"),
    ))
}
