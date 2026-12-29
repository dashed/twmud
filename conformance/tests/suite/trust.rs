//! Whatever does not fit together in what spock, or a driver, leaves behind is refused, however good the
//! report looks (src/spock.rs). Each time something stands in for one of the two and gets one thing wrong.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::spock_test;
use conformance::scratch;
use conformance::spock::{Expected, Test, agrees, differs};

const DRIVER: &str = env!("CARGO_BIN_EXE_position-driver");

/// A program that does this.
fn stand_in(folder: &Path, name: &str, does: &str) -> PathBuf {
    let program = folder.join(name);
    fs::write(&program, format!("#!/usr/bin/env bash\n{does}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

/// A test of a rule in Rust that takes a second.
fn position(driver: impl AsRef<Path>, test: &str) -> Test {
    let of_it = spock_test("spec/position.spock").driver("position-driver", driver);
    of_it.only(test, 3, 1)
}

fn refused(test: &Test, expected: &[Expected], why: &str) {
    let wrong = test.run(expected).err();
    let wrong = wrong.unwrap_or_else(|| panic!("not refused: {why}"));
    assert!(wrong.contains(why), "{why}: {wrong}");
}

#[test]
fn a_good_report_is_not_enough() {
    let folder = scratch("trust");
    let by = |does: &str| {
        let list = r#"case " $* " in *" --list "*) exec spock "$@";; esac"#;
        let spock = stand_in(&folder, "spock", &format!("{list}\n{does}"));
        position(DRIVER, "position_rust").by(&spock)
    };
    let expected = [agrees("position_rust")];
    by(r#"spock "$@""#).run(&expected).unwrap();
    // Keep the genuine last value in both cases. Believing the last name
    // or seed count alone would still give a complete set of walks.
    let duplicate = r#"case " $* " in
        *" --list "*) spock "$@" | sed 's/"name"[[:space:]]*:/"name":"absent",&/';;
        *) exec spock "$@";;
    esac"#;
    let spock = stand_in(&folder, "spock", duplicate);
    let list = position(DRIVER, "position_rust").by(&spock);
    refused(&list, &expected, "repeated JSON field");
    let runs = by(r#"spock "$@" | sed 's/"seeds_run": 3/"seeds_run": 1, &/'"#);
    refused(&runs, &expected, "no list of reports: repeated JSON field");
    let invalid = by(r#"spock "$@" | sed 's/"missing_actions": \[\]/"missing_actions": [false]/'"#);
    refused(&invalid, &expected, "invalid missing action");
    let twice =
        by(r#"spock "$@" | sed 's/\("missing_actions": \)\[\]/\1["State::put","State::put"]/'"#);
    let absent = agrees("position_rust").without(&["State::put"]);
    refused(&twice, &[absent], "empty or duplicate missing action");
    let null = by(r#"spock "$@" | sed 's/"seeds_run": 3/"seeds_run": null/'"#);
    refused(&null, &expected, "no seed count");
    // The total is still seven if one worker takes the other's seed. Check the
    // requested split independently against spock and the driver.
    let pair = |does: &str| by(does).only("position_rust", 7, 2);
    pair(r#"spock "$@""#).run(&expected).unwrap();
    let reports = pair(
        r#"case " $* " in
        *" --seed-start 0 "*) spock "$@" | sed 's/"seeds_run": 3/"seeds_run": 4/';;
        *) spock "$@" | sed 's/"seeds_run": 4/"seeds_run": 3/';;
        esac"#,
    );
    refused(&reports, &expected, "part 0 reported 4 seeds, not 3");
    let walks = pair(
        r#"case " $* " in
        *" --seed-start 0 "*) count=4; want=3;;
        *) count=3; want=4;;
        esac
        for ((i=1; i<=$#; i++)); do
            if [[ ${!i} == --seeds ]]; then
                args=("$@")
                args[i]=$count
                spock "${args[@]}" | sed "s/\"seeds_run\": $count/\"seeds_run\": $want/"
                exit
            fi
        done
        exit 1"#,
    );
    refused(&walks, &expected, "part 0 took 4 walks, not 3");

    for (does, why) in [
        (r#"spock "$@"; exit 1"#, "it ended with 1, and 0 of its 1"),
        (r#"spock "$@"; exit 150"#, "it ended with 150, and 0"),
        (r#"spock "$@"; kill -9 $$"#, "a signal has ended it"),
        ("echo '[]'", "it reports nothing"),
        ("true", "it reports nothing"),
        (r#"spock "$@" | head -n 9"#, "no list of reports"),
        (
            r#"spock "$@" | sed 's/"passed": true/"passed": false/'"#,
            "it ended with 0, and 1 of its 1",
        ),
        (
            r#"spock "$@" | sed 's/"actual": "ok"/"actual": "error"/'"#,
            "it should be ok",
        ),
        (
            r#"spock "$@" | sed 's/position_rust/position_cpp/'"#,
            "it should be ok",
        ),
        (
            r#"spock "$@" | sed 's/"seeds_run": 3/"seeds_run": 2/'"#,
            "it ran 2 seeds, not 3",
        ),
        (
            r#"all=$(spock "$@"); echo "${all%]},${all#[}""#,
            "it reports 2 tests, and not 1",
        ),
        // It says three, and has done two.
        (
            r#"all="$*"; spock ${all/--seeds 3/--seeds 2} | sed 's/"seeds_run": 2/"seeds_run": 3/'"#,
            "was led on 2 walks, not 3",
        ),
        (
            r#"spock "$@" | sed 's/"missing_actions": \[\]/"missing_actions": ["State::put"]/'"#,
            r#"no walk takes Some({"State::put"})"#,
        ),
    ] {
        refused(&by(does), &expected, why);
    }
    fs::remove_dir_all(folder).unwrap();
}

/// spock does not look at how a driver ends. It may be a sanitizer that has something to say then.
#[test]
fn a_driver_that_ends_badly_is_noticed() {
    let folder = scratch("trust");
    for (ends, why) in [
        ("exit 3", r#"the driver "--rust" ended with 3"#),
        ("kill -9 $$", r#"a signal has ended the driver "--rust""#),
    ] {
        let does = format!("{DRIVER} \"$@\"\n{ends}");
        let driver = stand_in(&folder, "driver", &does);
        let test = position(driver, "position_rust");
        refused(&test, &[agrees("position_rust")], why);
    }
    fs::remove_dir_all(folder).unwrap();
}

/// A mistake has to be noticed for what it is.
#[test]
fn a_walk_goes_wrong_where_it_should() {
    let test = |name: &str| position(DRIVER, name);
    let (right, wrong) = ("position_rust", "position_off_by_one");
    let as_it_is = differs(wrong, "State::change", &["position"]);
    test(wrong).run(std::slice::from_ref(&as_it_is)).unwrap();
    for (step, fields) in [
        ("State::put", &["position"][..]),
        ("State::change", &["hit_points"]),
        ("State::change", &["hit_points", "position"]),
        ("State::change", &[]),
    ] {
        let expected = differs(wrong, step, fields);
        refused(&test(wrong), &[expected], "it goes wrong elsewhere");
    }
    refused(&test(wrong), &[agrees(wrong)], "the spec expects diverges");
    let expected = differs(right, "State::change", &["position"]);
    refused(&test(right), &[expected], "the spec expects ok");
    // Each step that never comes up is named, and only such steps; and each test.
    let expected = agrees(right).without(&["State::put"]);
    refused(&test(right), &[expected], "no walk takes Some({})");
    refused(&test(right), &[], "it has the tests");
    refused(&test(right), &[agrees(right), as_it_is], "it has the tests");
}

/// A refused request can leave bytes behind, even an old, correct archive.
/// The installer needs both a completed request and the pinned contents.
#[cfg(target_os = "linux")]
#[test]
fn a_tool_is_checked_before_use() {
    use std::process::Command;

    let folder = scratch("tool");
    let archive = folder.join("archive");
    let check = |status: &str| {
        let paths = [folder.as_path(), Path::new("/usr/bin"), Path::new("/bin")];
        Command::new(conformance::repo().join("conformance/get-tool.sh"))
            .args([
                "55c97802b397ef4da0d8e2ecf4a8fa33c1f4755da0eacec54c62cacbbcfd9713",
                "unused",
            ])
            .arg(&archive)
            .env("PATH", std::env::join_paths(paths).unwrap())
            .env("RESULT", status)
            .output()
            .unwrap()
            .status
            .code()
    };
    stand_in(&folder, "curl", r#"exit "$RESULT""#);
    fs::write(&archive, b"right\n").unwrap();
    assert_eq!(check("0"), Some(0), "accept the pinned file");
    assert_eq!(check("22"), Some(22), "the request must finish");
    fs::write(&archive, b"wrong\n").unwrap();
    assert_eq!(check("0"), Some(1), "check the downloaded bytes");
    fs::remove_dir_all(folder).unwrap();
}
