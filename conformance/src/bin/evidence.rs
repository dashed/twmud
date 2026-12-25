//! Fails unless the logs in the given folders show everything that `evidence.tsv` and
//! `inventory.tsv` ask for on this system, all of it for the commit that is checked out; and on the
//! other one too, if some of them are from there. Prints a report for that commit. README.md, "What
//! must have run", says how to make the logs.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use conformance::evidence::{On, folder, from_inventory, judge_all, may_be_slow, needs, too_slow};
use conformance::{inventory, properties, repo};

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
            eprintln!(
                "A test over a minute: \"How long a test may take\" in conformance/README.md."
            );
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("no evidence: {why}");
            ExitCode::FAILURE
        }
    }
}

fn check(folders: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut needs = list("evidence.tsv", needs)?;
    let may_be_slow = list("slow.tsv", may_be_slow)?;
    needs.extend(from_inventory(&needs, &inventory::list()));

    let commit = commit()?;
    let runs = folders.iter().map(|logs| folder(logs, &commit));
    let runs = runs.collect::<Result<Vec<_>, _>>()?;
    let system = On::here();
    let (mut problems, report) = judge_all(&needs, &runs, system);
    let places = properties::places(repo(), "conformance/tests/suite")?;
    let generated = folders.iter().zip(&runs);
    let generated = generated.map(|(logs, (from, _))| Ok((*from, properties::folder(logs)?)));
    let (wrong, inputs) =
        properties::judge(&places, &generated.collect::<Result<Vec<_>, String>>()?);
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
