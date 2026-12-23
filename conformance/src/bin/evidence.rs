//! Fails unless the logs in the given folders show everything that `evidence.tsv` and
//! `inventory.tsv` ask for on this system, all of it for the commit that is checked out. Prints
//! a report for that commit. README.md, "What must have run", says how to make the logs.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use conformance::evidence::{On, folder, from_inventory, judge, needs};
use conformance::{inventory, repo};

fn main() -> ExitCode {
    let folders: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match check(&folders) {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            eprintln!("{} missing or wrong:", problems.len());
            for problem in problems {
                eprintln!("  {problem}");
            }
            eprintln!("If that is meant, change conformance/evidence.tsv in the same commit.");
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("no evidence: {why}");
            ExitCode::FAILURE
        }
    }
}

fn check(folders: &[PathBuf]) -> Result<Vec<String>, String> {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence.tsv");
    let text =
        std::fs::read_to_string(&list).map_err(|why| format!("{}: {why}", list.display()))?;
    let mut needs = needs(&text).map_err(|why| format!("{}: {why}", list.display()))?;
    needs.extend(from_inventory(&needs, &inventory::list()));

    let commit = commit()?;
    let mut ran = Vec::new();
    for logs in folders {
        ran.extend(folder(logs, &commit)?);
    }
    let system = On::here();
    let (problems, report) = judge(&needs, &ran, system);
    println!("### Evidence for {commit} on {system}\n\n{report}");
    Ok(problems)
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
