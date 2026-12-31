//! Fails unless the logs in the given folders show everything that `evidence.tsv` and
//! `inventory.tsv` ask for on this system, all of it for the commit that is checked out; and on the
//! other one too, if some of them are from there. Prints a report for that commit. README.md, "What
//! must have run", says how to make the logs.
//! With --rehearsal PACKAGE before the logs, require the two platforms,
//! a disposition for every registration and results for the same files.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use conformance::evidence::{
    On, from_inventory, judge_all, may_be_slow, needs, read_all, too_slow,
};
use conformance::{inventory, properties, repo};

fn main() -> ExitCode {
    let folders: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match check(&folders) {
        Ok(problems) if problems.is_empty() => {
            println!("\nNothing that the list asks for is missing or wrong.");
            ExitCode::SUCCESS
        }
        Ok(problems) => {
            println!(
                "\n**Evidence rejected. {} missing or wrong.**",
                problems.len()
            );
            eprintln!("{} missing or wrong:", problems.len());
            for problem in problems {
                eprintln!("  {problem}");
            }
            eprintln!("If that is meant, change conformance/evidence.tsv in the same commit.");
            eprintln!(
                "A test over a minute: \"How long a test may take\" in conformance/README.md."
            );
            ExitCode::FAILURE
        }
        Err(why) => {
            println!("**Evidence could not be checked.**");
            eprintln!("no evidence: {why}");
            ExitCode::FAILURE
        }
    }
}

fn check(folders: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut needs = list("evidence.tsv", needs)?;
    properties::registered(&needs)?;
    let may_be_slow = list("slow.tsv", may_be_slow)?;
    let rows = inventory::list();
    let (package, folders) = match folders {
        [mode, path, logs @ ..] if mode == Path::new("--rehearsal") => (Some(path), logs),
        [mode] if mode == Path::new("--rehearsal") => {
            return Err("expected --rehearsal PACKAGE LOGS...".into());
        }
        _ => (None, folders),
    };

    let commit = commit()?;
    let runs = read_all(folders, &commit)?;
    let system = On::here();
    let (mut problems, report) = if let Some(path) = package {
        let mut live_observations = Vec::new();
        let mut timing_report: Option<String> = None;
        for (logs, (from, _)) in folders.iter().zip(&runs) {
            if *from == On::Linux {
                live_observations.extend(inventory::behavior::read_folder(
                    logs,
                    &commit,
                    &from.to_string(),
                )?);
                let candidate = logs.join(conformance::evidence::timing::REPORT);
                if candidate.is_file() {
                    if timing_report.is_some() {
                        return Err("more than one timing.json report in rehearsal logs".into());
                    }
                    timing_report = Some(
                        std::fs::read_to_string(&candidate)
                            .map_err(|why| format!("{}: {why}", candidate.display()))?,
                    );
                }
            }
        }
        conformance::evidence::rehearsal::review(
            path,
            &commit,
            &rows,
            &needs,
            &runs,
            &live_observations,
            timing_report.as_deref(),
        )?
    } else {
        needs.extend(from_inventory(&needs, &rows));
        judge_all(&needs, &runs, system)
    };
    let places = properties::places(repo(), "conformance/tests/suite")?;
    let generated = folders.iter().zip(&runs);
    let generated = generated.map(|(logs, (from, tests))| {
        let rows = properties::folder(logs)?;
        if let Err(why) = properties::scenarios(&rows, tests) {
            problems.push(format!("{}: {why}", logs.display()));
        }
        Ok((*from, rows))
    });
    let generated = generated.collect::<Result<Vec<_>, String>>()?;
    let (wrong, inputs) = properties::judge(&places, &generated, &needs);
    println!("### Evidence for {commit} on {system}\n\n{report}\n{inputs}");
    problems.extend(wrong);
    let slow = runs.iter().flat_map(|(_, ran)| too_slow(&may_be_slow, ran));
    let slow: Vec<_> = slow.collect();
    for test in &slow {
        println!("- **{test}**");
    }
    problems.extend(slow);
    Ok(problems)
}

/// One of the lists in `conformance/`.
fn list<T>(name: &str, read: impl Fn(&str) -> Result<T, String>) -> Result<T, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    let text = std::fs::read_to_string(&path).map_err(|why| why.to_string());
    let list = text.and_then(|text| read(&text));
    list.map_err(|why| format!("{}: {why}", path.display()))
}

/// The commit of this checkout, and `-dirty` when a file that git knows was changed since.
fn commit() -> Result<String, String> {
    let output = Command::new("git")
        .args([
            "describe",
            "--always",
            "--dirty",
            "--abbrev=40",
            "--exclude=*",
        ])
        .current_dir(repo())
        .output()
        .map_err(|why| format!("run git: {why}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
