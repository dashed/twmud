//! The model of programs that run inside each other, spec/programs.spock, and both servers.

use std::path::Path;
use std::process::Command;

use conformance::repo;
use serde_json::Value;

/// Spock starts programs and has people leave, and both servers show what comes of it. The one
/// where whoever has left still counts as there has to be noticed.
#[test]
fn both_do_what_the_spec_says() {
    let program = Path::new(env!("CARGO_BIN_EXE_programs-driver"));
    // Built once, before spock starts the driver.
    conformance::compile::driver("programs", conformance::compile::Build::Normal);
    let output = Command::new("spock")
        .current_dir(repo())
        .args(["test", "spec/programs_driven.slow", "--json", "--entry-bin"])
        .arg(format!("programs-driver={}", program.display()))
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout);
    println!("{text}"); // shown when the test fails
    let report: Vec<Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&output.stderr)));
    let results: Vec<_> = report
        .iter()
        .map(|test| {
            (
                test["name"].as_str().unwrap(),
                test["actual"].as_str().unwrap(),
            )
        })
        .collect();
    let expected = [
        ("programs_cpp", "ok"),
        ("programs_rust", "ok"),
        ("programs_remember", "diverges"),
    ];
    assert_eq!(results, expected);
    for test in &report[..2] {
        assert_eq!(test["missing_actions"], Value::Array(Vec::new()));
        assert_eq!(test["missing_fields"], serde_json::json!(["steps"]));
    }
}
