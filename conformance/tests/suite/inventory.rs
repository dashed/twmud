//! `inventory.tsv` against the server that was built. The list is of the Linux build.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::sync::OnceLock;

use conformance::compile::{Build, sources};
use conformance::inventory::behavior;
use conformance::inventory::{
    COMMAND, Coverage, FACTS, Row, SWEEP, Tables, differences, functions, is_extracted, list,
    parse, path, prefixes, tables, updated, updating, write,
};
use conformance::repo;

const HOW: &str = "If the change is meant, run\n  \
    INVENTORY_UPDATE=1 cargo test -p conformance inventory::the_list\n\
    and look at the difference before you commit it.";

/// Every command, special procedure, program and reset that the server has once it has booted
/// is in the list as it is, and every other row still says something true.
#[test]
fn the_list_is_what_the_server_has() {
    let built = tables(Build::Normal);
    if updating() {
        write(&updated(&list(), &built));
    }
    let list = list();
    let mut problems = differences(&list, &built);
    for row in &list {
        let wrong = [wrong_source(row), wrong_evidence(row), wrong_note(row)];
        problems.extend(
            wrong
                .iter()
                .flatten()
                .map(|w| format!("{}: {w}", row.key())),
        );
    }
    problems.extend(behavior::check_rows(
        &list,
        &behavior::committed(),
        Some(crate::evidence::behavior_witnesses()),
        None,
    ));
    assert!(
        problems.is_empty(),
        "{} differs from the server:\n{}\n\n{HOW}",
        path().display(),
        problems.join("\n")
    );
    summary(&list);
}

/// A handler that the server does not have, or a place in its source that is not there.
fn wrong_source(row: &Row) -> Option<String> {
    static FUNCTIONS: OnceLock<BTreeSet<String>> = OnceLock::new();
    let handler = row.handler();
    if row.coverage == Coverage::Retired || handler == "-" {
        return None;
    }
    if !FUNCTIONS
        .get_or_init(|| functions(Build::Normal))
        .contains(handler)
    {
        return Some(format!("the server has no function {handler}"));
    }
    if is_extracted(&row.kind) {
        return None;
    }
    // `FILE`, which has the handler, or `FILE: TEXT`.
    let (file, text) = row
        .place()
        .split_once(": ")
        .unwrap_or((row.place(), handler));
    let source = fs::read(sources(Build::Normal).join(file)).unwrap_or_default();
    let found = String::from_utf8_lossy(&source).contains(text);
    (!found).then(|| format!("no {text:?} in the patched {file}"))
}

/// Evidence that is no test, or none that the default suite runs on Linux.
fn wrong_evidence(row: &Row) -> Option<String> {
    // The table comparison checks omitted handlers against what the
    // running game offers. It never exercises such a handler.
    const TABLE: &str = "commands::the_table_is_the_servers";
    let omitted = row.kind == COMMAND
        && game::commands::Command::find(row.name.as_bytes()).is_some_and(|word| {
            word.name() == row.name && server::handlers::LEFT_OUT.contains(&word.handler())
        });
    if row.kind == COMMAND && matches!(row.coverage, Coverage::Rust | Coverage::Changed) {
        if omitted {
            if row.coverage != Coverage::Changed || !row.evidence.iter().any(|e| e == TABLE) {
                return Some("the table comparison must show the deliberate omission".into());
            }
        } else if !row
            .evidence
            .iter()
            .any(|e| crate::evidence::observes_pair(e))
        {
            return Some("no paired story exercises this spelling".into());
        }
    }
    // One story still needs both seeds after its two tellings became
    // separate tests. Neither half can stand for the other.
    if row.kind == COMMAND {
        let claims = |name| row.evidence.iter().any(|e| e == name);
        if claims("stories::commands_of_gods_do_the_same")
            != claims("stories::commands_of_gods_do_the_same_again")
        {
            return Some("only one seed of the gods story".into());
        }
    }
    let wrong = |test: &String| {
        let support = omitted && row.coverage == Coverage::Changed && test == TABLE;
        test != SWEEP && !crate::evidence::observes(test, row.kind == COMMAND && !support)
    };
    let test = row.evidence.iter().find(|t| wrong(t))?;
    Some(format!(
        "its evidence {test} is no test of the default suite, or reports no commands"
    ))
}

/// A patch that is not there.
fn wrong_note(row: &Row) -> Option<String> {
    let mut patches = row
        .note
        .split_whitespace()
        .filter(|w| w.contains("compat/"));
    let gone = patches.find(|w| !repo().join(w.trim_matches(['(', ')', ',', ';'])).is_file())?;
    Some(format!("its note names {gone}, which is not there"))
}

/// What is not covered, in the log of every run: not with `println!`, which the test program only
/// shows when a test fails.
fn summary(list: &[Row]) {
    let mut kinds: BTreeMap<&str, BTreeMap<Coverage, usize>> = BTreeMap::new();
    for row in list {
        *kinds
            .entry(&row.kind)
            .or_default()
            .entry(row.coverage)
            .or_default() += 1;
    }
    let ran =
        |r: &&Row| r.coverage == Coverage::Unobserved && r.evidence.iter().any(|e| e == SWEEP);
    let mut text = String::from("\n");
    for (kind, counts) in kinds {
        let counts: Vec<String> = counts.iter().map(|(c, n)| format!("{n} {c}")).collect();
        text += &format!("inventory: {kind}: {}\n", counts.join(", "));
    }
    let ran = list.iter().filter(ran).count();
    text += &format!("inventory: the sweep ran {ran} of the unobserved commands\n");
    std::io::stdout().write_all(text.as_bytes()).unwrap();
}

/// The sanitizer build and the one that `tw` makes for players have the same tables.
#[test]
fn every_build_has_the_same_tables() {
    let normal = tables(Build::Normal);
    for build in [Build::Sanitize, Build::Players] {
        let other = tables(build);
        let problems = differences(&normal.rows, &other);
        assert!(problems.is_empty(), "{build:?}:\n{}", problems.join("\n"));
        assert_eq!(normal, other, "{build:?}");
    }
}

/// The tables of a server that has exactly what is in `list`.
fn server_of(list: &[Row]) -> Tables {
    Tables {
        rows: list
            .iter()
            .filter(|r| is_extracted(&r.kind) && r.coverage != Coverage::Retired)
            .cloned()
            .collect(),
        prefixes: prefixes(list),
    }
}

/// The list and the tables after a change to the row `key`.
fn changed(key: &str, change: impl FnOnce(&mut Vec<Row>, usize)) -> Vec<String> {
    let list = list();
    let mut rows = list.clone();
    let at = rows.iter().position(|r| r.key() == key).unwrap();
    change(&mut rows, at);
    differences(&list, &server_of(&rows))
}

/// Whichever entry disappears or appears, the difference names it.
#[test]
fn every_entry_is_missed() {
    let list = list();
    let whole = server_of(&list);
    assert!(whole.rows.len() > 700);
    assert_eq!(differences(&list, &whole), Vec::<String>::new());
    let all = |what: &str| -> Vec<String> {
        let keys = whole.rows.iter().map(Row::key);
        keys.map(|key| format!("{key}: {what} the server"))
            .collect()
    };
    let empty = Tables {
        rows: Vec::new(),
        prefixes: whole.prefixes.clone(),
    };
    assert_eq!(differences(&list, &empty), all("gone from"));
    let mut new = differences(&[], &whole);
    new.truncate(whole.rows.len());
    assert_eq!(new, all("new in"));
}

/// Two commands have the index 454, `mpstat` and `autosplit`: without one, the index is still
/// there.
#[test]
fn a_change_to_a_command_is_named() {
    let index = |rows: &[Row]| rows.iter().filter(|r| r.facts[0] == "454").count();
    assert_eq!(index(&list()), 2);
    let gone = changed("command mpstat", |rows, at| {
        rows.remove(at);
        assert_eq!(index(rows), 1);
    });
    assert_eq!(gone[0], "command mpstat: gone from the server");
    assert_eq!(gone.iter().filter(|p| p.starts_with("command")).count(), 1);

    // Another handler is a change of the same command, not another command.
    let handler = changed("command look", |rows, at| {
        rows[at].facts[1] = "do_see".into()
    });
    assert_eq!(
        handler,
        ["command look: handler is do_see, and was do_look"]
    );

    let changes = [
        ("index", "511"),
        ("posture", "Dead"),
        ("level", "7"),
        ("privilege", "high"),
    ];
    for (fact, value) in changes {
        let n = FACTS.iter().position(|f| *f == fact).unwrap();
        let found = changed("command kill", |rows, at| rows[at].facts[n] = value.into());
        assert_eq!(found.len(), 1, "{found:?}");
        let start = format!("command kill: {fact} is {value}, and was ");
        assert!(found[0].starts_with(&start), "{found:?}");
    }

    // `ki` selects kiss. Were kill before it, `ki` would select that.
    let order = changed("command kill", |rows, at| {
        let mut kill = rows.remove(at);
        kill.facts[5] = "k".into();
        rows.insert(0, kill);
        let kiss = rows.iter_mut().find(|r| r.name == "kiss").unwrap();
        kiss.facts[5] = "kis".into();
    });
    for part in [
        "command kill: now comes before command north",
        "the word ki: selects kill, and was kiss",
    ] {
        assert!(order.iter().any(|p| p == part), "{order:?}");
    }
}

/// A claim without a test, or a change without a reason, is not a list.
#[test]
fn a_row_that_claims_too_much_is_refused() {
    let text = fs::read_to_string(path()).unwrap();
    let look = text
        .lines()
        .find(|l| l.starts_with("command\tlook\t"))
        .unwrap();
    let cells: Vec<&str> = look.split('\t').collect();
    let with = |coverage: &str, evidence: &str, note: &str| {
        let row = [&cells[..9], &[coverage, evidence, note]].concat();
        parse(&text.replace(look, &row.join("\t")))
    };
    assert!(with("characterized", "game::a_test", "-").is_ok());
    assert!(with("unobserved", SWEEP, "-").is_ok());
    let check = |test| {
        let rows = with("rust", test, "-").unwrap();
        let row = rows.iter().find(|row| row.key() == "command look").unwrap();
        wrong_evidence(row)
    };
    // A real C++ observation of look is still insufficient for a Rust claim.
    let old = "game::a_gift_to_lattimore_changes_him_and_not_the_giver";
    assert!(check(old).is_some());
    assert!(check("stories::commands_do_the_same").is_none());
    let first = "stories::commands_of_gods_do_the_same";
    let next = "stories::commands_of_gods_do_the_same_again";
    assert!(check(first).is_some());
    assert!(check(next).is_some());
    assert!(check(&format!("{first} {next}")).is_none());
    for (coverage, evidence, note, why) in [
        (
            "characterized",
            "-",
            "-",
            "characterized, but no test shows it",
        ),
        ("compared", SWEEP, "-", "compared, but no test shows it"),
        ("rust", "-", "-", "rust, but no test shows it"),
        (
            "unobserved",
            "game::a_test",
            "-",
            "unobserved, but a test shows it",
        ),
        ("retired", "-", "-", "retired, but no note says why"),
        ("changed", "-", "-", "changed, but no note says why"),
        ("seen", "-", "-", "no coverage is called \"seen\""),
    ] {
        let wrong = with(coverage, evidence, note).unwrap_err();
        assert!(wrong.contains(why), "{wrong}");
    }
    let mut reset = list()
        .into_iter()
        .find(|row| row.kind == "zone reset")
        .unwrap();
    reset.evidence = vec!["zones::resets::every_shipped_zone_is_reset_as_in_the_original".into()];
    assert_eq!(wrong_evidence(&reset), None);
    let mut command = reset.clone();
    command.kind = COMMAND.into();
    assert!(wrong_evidence(&command).is_some());
    for name in [
        "zones/resets::every_shipped_zone_is_reset_as_in_the_original",
        "zones::every_shipped_zone_is_reset_as_in_the_original",
        "zones::resets::never_ran",
        "timeline::rewinds_conform_to_the_spec",
        "play::the_server_is_confined",
        "save_trace::the_old_save_order_is_rejected",
    ] {
        reset.evidence = vec![name.into()];
        let error = wrong_evidence(&reset).expect("only an ordinary Linux test counts");
        assert!(error.contains(name), "{error}");
    }
    let twice = parse(&format!("{text}{look}\n")).unwrap_err();
    assert!(twice.contains("command look is there twice"), "{twice}");

    // Issue #991: non-command rows require independent C++/Rust behavioral observations matching
    // their exact registration and cited test.
    let rows = list();
    let committed = behavior::committed();
    let witnesses = crate::evidence::behavior_witnesses();
    let agg_row = rows
        .iter()
        .find(|r| r.kind == "mob special" && r.name == "AGGRESSIVE")
        .unwrap()
        .clone();
    let fido_row = rows
        .iter()
        .find(|r| r.kind == "mob special" && r.name == "fido")
        .unwrap()
        .clone();
    // Passing control: real AGGRESSIVE row with committed observations passes.
    assert_eq!(
        behavior::check_rows(
            std::slice::from_ref(&agg_row),
            &committed,
            Some(witnesses),
            None
        ),
        Vec::<String>::new()
    );
    // Failing control 1: calendar substitution on mob special AGGRESSIVE is rejected.
    let mut cal_sub = agg_row.clone();
    cal_sub.evidence = vec!["calendar::both_clocks_follow_the_model".into()];
    let bad_cal = behavior::check_rows(&[cal_sub], &committed, Some(witnesses), None);
    assert!(
        bad_cal.iter().any(|w| w.contains("mob special AGGRESSIVE")),
        "{bad_cal:?}"
    );
    // Failing control 2: swapping two genuine gameplay references in the same subsystem is rejected.
    let mut agg_narrow = agg_row.clone();
    agg_narrow.evidence = vec!["procedures::turns::a_dog_eats_what_it_eats_in_the_server".into()];
    let mut fido_narrow = fido_row.clone();
    fido_narrow.evidence =
        vec!["procedures::turns::a_guard_does_what_it_does_in_the_server".into()];
    let bad_swap = behavior::check_rows(
        &[agg_narrow, fido_narrow],
        &committed,
        Some(witnesses),
        None,
    );
    assert!(
        bad_swap
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE"))
            && bad_swap.iter().any(|w| w.contains("mob special fido")),
        "{bad_swap:?}"
    );
    // Failing control 3: one-sided and mismatched observations are rejected.
    let mut one_sided_cpp = committed.clone();
    for obs in &mut one_sided_cpp {
        if obs.kind == "mob special" && obs.name == "AGGRESSIVE" {
            obs.rust_result = behavior::ABSENT.into();
        }
    }
    let bad_cpp_only = behavior::check_rows(
        std::slice::from_ref(&agg_row),
        &one_sided_cpp,
        Some(witnesses),
        None,
    );
    assert!(
        bad_cpp_only
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE") && w.contains("missing Rust result")),
        "{bad_cpp_only:?}"
    );
    let mut mismatched = committed;
    for obs in &mut mismatched {
        if obs.kind == "mob special" && obs.name == "AGGRESSIVE" {
            obs.rust_result = "diverged".into();
        }
    }
    let bad_mismatch = behavior::check_rows(
        std::slice::from_ref(&agg_row),
        &mismatched,
        Some(witnesses),
        None,
    );
    assert!(
        bad_mismatch
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE") && w.contains("mismatched")),
        "{bad_mismatch:?}"
    );
}
