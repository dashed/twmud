//! ASSURANCE.md claims nothing that the evidence does not have.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use conformance::evidence::{Id, Kind, Need, needs};
use conformance::repo;

mod advances;
mod limits;

/// A line of the table: a guarantee, and how well it is shown.
struct Row<'a> {
    id: &'a str,
    claim: &'a str,
    exhibits: Vec<&'a str>,
    capability: &'a str,
    owner: &'a str,
    reference: &'a str,
    goal: &'a str,
    partial: bool,
    /// On the C++ server, and on the Rust one.
    now: [Option<u8>; 2],
    /// Whether the Rust server is at the goal, and not in part only.
    reached: bool,
    order: &'a str,
}

/// `-`, `L3` or `L3 part`.
fn level(text: &str) -> Option<u8> {
    if text == "-" {
        return None;
    }
    let number = text.strip_suffix(" part").unwrap_or(text);
    let number = number.strip_prefix('L').and_then(|n| n.parse().ok());
    match number {
        Some(number @ 1..=6) => Some(number),
        _ => panic!("{text:?} is no level"),
    }
}

/// The cells of the lines that begin with `| A1 |`, if there are `N`.
fn lines<const N: usize>(text: &str) -> Vec<[&str; N]> {
    text.lines().filter_map(cells).collect()
}

fn cells<const N: usize>(line: &str) -> Option<[&str; N]> {
    let cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
    let id = cells.first()?.strip_prefix(['A', 'B', 'C'])?;
    id.parse::<u8>().ok()?;
    cells.try_into().ok()
}

/// The proof and caller rows. A reason in place of a compiler refusal
/// is part of the reviewed scope even though it has no result name.
fn exhibit(line: &str) -> Option<&str> {
    cells::<4>(line)
        .map(|r| r[0])
        .or_else(|| cells::<2>(line).map(|r| r[0]))
}

fn rows(text: &str) -> Vec<Row<'_>> {
    let mut exhibits: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for line in text.lines() {
        if let Some(id) = exhibit(line) {
            exhibits.entry(id).or_default().push(line);
        }
    }
    let row = |[id, claim, owner, capability, cpp, rust, goal, order]: [_; 8]| Row {
        id,
        claim,
        exhibits: exhibits.remove(id).unwrap_or_default(),
        owner,
        reference: cpp,
        goal,
        partial: rust.ends_with(" part"),
        capability: capability.trim_matches('`'),
        now: [level(cpp), level(rust)],
        reached: level(rust) >= level(goal) && !rust.ends_with(" part"),
        order,
    };
    lines(text).into_iter().map(row).collect()
}

/// `refuted(NAME)` is `refuted`, and the theorem whose claim it is about. Any other outcome is itself.
fn refuted_claim(outcome: &str) -> (&str, Option<&str>) {
    let of = outcome.strip_prefix("refuted(");
    match of.and_then(|of| of.strip_suffix(')')) {
        Some(of) => ("refuted", Some(of)),
        None => (outcome, None),
    }
}

/// L6 needs a theorem with this name. Check.lean sees to it that such a theorem proves the claim
/// `EachStepIsOneOfTheModel`, and that this one is written among the claims.
const REFINES: &str = "::each_step_is_one_of_the_model";

/// What is wrong with the line of the second table that says what carries L5 or L6 for `row`.
fn carried(row: &Row, text: &str, evidence: &[Need], named: &mut BTreeSet<Id>) -> Vec<String> {
    let lines = lines::<4>(text);
    let line: Vec<_> = lines.iter().filter(|line| line[0] == row.id).collect();
    let [[_, proved, refuted, refused]] = line[..] else {
        return vec![format!("{} lines say what carries it", line.len())];
    };
    let names = |cell: &str| -> Vec<String> {
        let names = cell.split('`').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    };
    let mut wrong = Vec::new();
    let through = self::lines::<2>(text);
    let through: Vec<_> = through.iter().filter(|line| line[0] == row.id).collect();
    match through[..] {
        [line] if line[1].is_empty() => wrong.push("who goes through it is blank".to_owned()),
        [_] => {}
        _ => wrong.push(format!("{} lines say who goes through it", through.len())),
    }
    if row.now[1] == Some(6) && !names(proved).iter().any(|name| name.ends_with(REFINES)) {
        wrong.push("nothing shows that each step is one of the model".to_owned());
    }
    for (cell, kind, outcome) in [
        (proved, Kind::Proof, "proved"),
        (refuted, Kind::Proof, "refuted"),
        (refused, Kind::Refused, "ok"),
    ] {
        let names = names(cell);
        // Where nothing could be written around it, there is a reason in the place of a name.
        if names.is_empty() && (kind == Kind::Proof || cell.len() < 10) {
            wrong.push(format!("nothing is {outcome}"));
        }
        for name in names {
            let is_it = |n: &Need| {
                let (found, of) = refuted_claim(&n.outcome);
                (n.id.name.as_str(), n.capability.as_str()) == (name.as_str(), row.capability)
                    && (n.kind, found) == (kind, outcome)
                    // That something else is false of wrong code says nothing about what is proved here.
                    && of.is_none_or(|of| proved.contains(&format!("`{of}`")))
            };
            let mut matching = evidence.iter().filter(|n| is_it(n));
            match (matching.next(), matching.next()) {
                (Some(n), None) if named.insert(n.id.clone()) => {}
                (None, _) => wrong.push(format!("{name} is not there as {outcome}")),
                _ => wrong.push(format!("{name} is there twice as {outcome}")),
            }
        }
    }
    wrong
}

type Claims<'a> = BTreeMap<&'a str, (Row<'a>, limits::Support<'a>)>;

fn checked<'a>(
    text: &'a str,
    reviews: &'a str,
    evidence: &[Need],
) -> Result<Claims<'a>, Vec<String>> {
    let mut claims = BTreeMap::new();
    let mut wrong = Vec::new();
    let mut kinds: BTreeMap<&str, BTreeSet<Kind>> = BTreeMap::new();
    for need in evidence {
        kinds.entry(&need.capability).or_default().insert(need.kind);
    }
    let mut ids = BTreeSet::new();
    let mut reviews = limits::reviews(reviews);
    for row in rows(text) {
        let mut say = |what: &str| wrong.push(format!("{}: {what}", row.id));
        if !ids.insert(row.id) {
            say("is there twice");
        }
        if !text.contains(&format!("### {} ", row.id))
            && !text.contains(&format!("**{}** ", row.id))
            && !["done", "with each part"].contains(&row.order)
        {
            say("has no text");
        }
        let checked = reviews
            .remove(row.id)
            .ok_or_else(|| "no evidence review".to_owned())
            .and_then(|review| review.check(&row, text, evidence));
        if let Err(why) = &checked {
            say(&format!("review: {why}"));
        }
        let Some(there) = kinds.get(row.capability) else {
            say("its capability has no evidence");
            continue;
        };
        let ran = there.contains(&Kind::Trace) || there.contains(&Kind::Live);
        let mut named = BTreeSet::new();
        let [cpp, _] = row.now;
        if cpp.is_some_and(|level| level > 3) {
            say("the C++ server stops at L3");
        }
        for level in row.now.into_iter().flatten() {
            match level {
                1 | 2 | 6 if !there.contains(&Kind::Model) => say("no model"),
                3.. if !ran => say("nothing ran the program"),
                4 if !there.contains(&Kind::Refused) => say("nothing shows what does not compile"),
                5 | 6 => carried(&row, text, evidence, &mut named)
                    .iter()
                    .for_each(|what| say(what)),
                _ => {}
            }
        }
        if (row.reached && checked.is_ok()) != (row.order == "done") {
            say("is done when its goal is reached, and not before");
        }
        if let Ok(mut bound) = checked {
            bound.carried = named;
            claims.insert(row.id, (row, bound));
        }
    }
    for id in reviews.keys() {
        wrong.push(format!("{id}: missing guarantee"));
    }
    if wrong.is_empty() {
        Ok(claims)
    } else {
        Err(wrong)
    }
}

fn problems(text: &str, evidence: &[Need]) -> Vec<String> {
    checked(text, limits::CURRENT, evidence)
        .err()
        .unwrap_or_default()
}

fn document() -> String {
    fs::read_to_string(repo().join("ASSURANCE.md")).unwrap()
}

fn evidence() -> Vec<Need> {
    needs(&fs::read_to_string(repo().join("conformance/evidence.tsv")).unwrap()).unwrap()
}

#[test]
fn each_level_has_its_evidence() {
    let text = document();
    let rows = rows(&text);
    assert!(rows.len() > 10, "the table is not found");
    // Nor is there anything about a level that nobody claims.
    let proved = rows.iter().filter(|row| row.now[1] >= Some(5)).count();
    assert_eq!(lines::<4>(&text).len(), proved);
    assert_eq!(lines::<2>(&text).len(), proved);
    let found = problems(&text, &evidence());
    assert_eq!(found, Vec::<String>::new());
    advances::requested();
}

/// Each kind of wrong claim is noticed, and named with its guarantee.
#[test]
fn a_claim_too_many_is_noticed() {
    advances::check_coordinated_edits();
    let text = document();
    let evidence = evidence();
    let changed = |from: &str, to: &str| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        problems(&text.replacen(from, to, 1), &evidence)
    };
    let route = text
        .lines()
        .find(|line| line.starts_with("| B6 | `commands-through-interpret`"))
        .unwrap();
    let client = "| `client` | L3 part | - | L5 | 4 |";
    for (from, to, expected) in [
        (
            client,
            "| `copies` | L3 part | L4 | L5 | 4 |",
            "A10: nothing shows what does not compile",
        ),
        // There are proofs under this name, but none about who dies.
        (
            "| `life` | L3 part | L4 part | L5 | 3 |",
            "| `life` | L3 part | L5 | L5 | done |",
            "A6: 0 lines say what carries it",
        ),
        (
            "| `saves` | L3 | L5 part | L5 | 2 |",
            "| `saves` | L3 | L5 part | L5 | done |",
            "A1: is done when its goal is reached, and not before",
        ),
        (
            "| B6 | `game::commands::actor::proofs::who_may_use_a_command` |",
            "| B6 | `game::calendar::proofs::a_date_adds_up` |",
            "B6: game::calendar::proofs::a_date_adds_up is not there as proved",
        ),
        // It is there, and refutes a claim that this line does not name.
        (
            ", `rules::gold::the_sum_is_nothing`",
            "",
            "A5: rules::gold::whoever_pays_themselves_is_noticed is not there as refuted",
        ),
        (
            "| B6 | `game::commands::actor::proofs::who_may_use_a_command` |",
            "| B6 | by reading |",
            "B6: nothing is proved",
        ),
        (
            "`rules::timers::each_step_is_one_of_the_model`, ",
            "",
            "B1: nothing shows that each step is one of the model",
        ),
        (
            "`calendar::Date - compile fail #1`",
            "",
            "B4: nothing is ok",
        ),
        (
            client,
            "| `copies` | L5 | - | L5 | 4 |",
            "A10: the C++ server stops at L3",
        ),
        (
            client,
            "| `nothing` | L3 part | - | L5 | 4 |",
            "A10: its capability has no evidence",
        ),
        (
            client,
            "| `client` | L3 part | L3 | L5 | done |",
            "A10: is done when its goal is reached, and not before",
        ),
        ("### A9 ", "### ", "A9: has no text"),
        (
            "| B6 | `commands-through-interpret`",
            "| `commands-through-interpret`",
            "B6: 0 lines say who goes through it",
        ),
        (route, "| B6 |  |", "B6: who goes through it is blank"),
        ("| A4 | A handle", "| A3 | A handle", "A3: is there twice"),
    ] {
        let found = changed(from, to);
        assert!(found.contains(&expected.to_owned()), "{to}: {found:?}");
    }
    // Even changing both the level and the order cannot finish a guarantee.
    // The test includes partial results at goal, like A3 and B20.
    for mut row in lines::<8>(&text) {
        if row[7] == "done" {
            continue;
        }
        let from = format!("| {} |", row.join(" | "));
        row[5] = row[6];
        row[7] = "done";
        let wrong = changed(&from, &format!("| {} |", row.join(" | ")));
        let refused = format!("{}: review:", row[0]);
        assert!(
            wrong.iter().any(|why| why.starts_with(&refused)),
            "{}: {wrong:?}",
            row[0]
        );
    }
    for (from, to, why) in [
        (
            "| B20 | After a crash",
            "| After a crash",
            "B20: missing guarantee",
        ),
        (
            "| `abilities` | L3 | L3 | L5 | 6 |",
            "| `abilities` | L3 | L3 | L3 | done |",
            "B19: review: unreviewed owner, C++ coverage or goal",
        ),
        (
            "| `telling` | L3 part | L4 part | L5 | 4 |",
            "| `telling` | L3 part | L4 | L5 | 4 |",
            "A9: review: still open",
        ),
        (
            "| `life` | L3 part | L4 part | L5 | 3 |",
            "| `life` | L3 | L4 part | L5 | 3 |",
            "A6: review: unreviewed owner, C++ coverage or goal",
        ),
        (
            "| `client` | L3 part | - | L5 | 4 |",
            "| `client` | L3 part | L3 part | L5 | 4 |",
            "A10: review: the review goes only",
        ),
        (
            "| `game::last_corpse`, `World` |",
            "| `World` |",
            "B20: review: unreviewed owner, C++ coverage or goal",
        ),
    ] {
        let wrong = changed(from, to);
        assert!(wrong.iter().any(|w| w.starts_with(why)), "{to}: {wrong:?}");
    }
    // A8 must also fail if the review still lists the earlier ownership gap.
    let old = limits::CURRENT
        .lines()
        .find(|line| line.starts_with("A8\t"))
        .unwrap();
    let (claims, _) = old.rsplit_once('\t').unwrap();
    let open = format!("{claims}\tthe complete sequence of admission and takeover");
    let review = limits::CURRENT.replace(old, &open);
    let wrong = checked(&text, &review, &evidence).err().unwrap_or_default();
    assert!(
        wrong
            .iter()
            .any(|why| why.starts_with("A8: review: still open")),
        "{wrong:?}"
    );
    // Evidence from a neighbour with the same capability or a different outcome
    // of the very same check cannot be substituted for what the review names.
    for (id, name) in [
        ("A1", "saves::generated_saves_are_exact"),
        ("A1", "saved::a_character_is_read_exactly"),
        ("A1", "saved::the_cpp_server_reads_what_we_write"),
        ("A3", "places::everything_is_where_it_is_in_the_server"),
        ("A8", "login::logins_conform"),
        ("A8", "session::logins_go_the_same_way"),
        ("A8", "session::both_control_bodies_as_the_spec_says"),
        ("A8", "session::without_passwords_a_name_is_enough"),
        ("A8", "rules::session::ownership::seats::session_control"),
        (
            "A8",
            "rules::session::ownership::seats::leaving_the_old_controller_on_discard_is_noticed",
        ),
        ("A8", "session::player::Seat - compile fail #1"),
        (
            "A11",
            "savefile::read::a_text_that_goes_on_for_ever_is_noticed",
        ),
        ("B1", "rules::timers::one_look_only_is_not_in_the_model"),
        ("B13", "turns::a_monster_has_the_same_turn_as_in_the_server"),
        ("B17", "boards::a_board_conforms_to_its_model_in_cpp"),
        ("B17", "boards::a_board_conforms_to_its_model_in_rust"),
        ("B20", "last_corpse - compile fail #1"),
        ("C2", "bug_lock_held_by_tw_only"),
    ] {
        let mut less = evidence.clone();
        let entry = less.iter_mut().find(|n| n.id.name == name).unwrap();
        entry.outcome = "another".into();
        let wrong = problems(&text, &less);
        let refused = format!("{id}: review: missing comparison or control");
        assert!(
            wrong.iter().any(|why| why.starts_with(&refused)),
            "{name}: {wrong:?}"
        );
    }

    let without: Vec<Need> = evidence
        .into_iter()
        .filter(|n| refuted_claim(&n.outcome).0 != "refuted")
        .collect();
    let found = problems(&text, &without);
    assert!(
        found.iter().any(|p| p.ends_with("is not there as refuted")),
        "{found:?}"
    );
}

/// A pair is proved for the inputs that it takes, and ASSURANCE.md says for each which these are, and
/// what looks at the others.
#[test]
fn each_pair_says_for_which_inputs_it_is_proved() {
    let document = document();
    let table = document.split("\n| Pair |").nth(1).unwrap();
    let lines: Vec<&str> = (table.lines().skip(2))
        .map_while(|line| line.strip_prefix("| `"))
        .collect();
    let said: Vec<&str> = (lines.iter())
        .map(|line| line.split('`').next().unwrap())
        .collect();
    let mut pairs: Vec<String> = files("conformance/equal/src", ".c")
        .into_iter()
        .map(|(path, _)| path.with_extension("").to_str().unwrap().to_owned())
        .collect();
    pairs.sort();
    assert_eq!(said, pairs);
    let evidence = fs::read_to_string(repo().join("conformance/evidence.tsv")).unwrap();
    for name in lines.iter().flat_map(|line| line.split('`')) {
        let is_there = !name.contains("::") || evidence.contains(&format!("\t{name}"));
        assert!(is_there, "{name} is gone");
    }
}

/// The files below `folder` that end with `end`, by their path in it, and what is in them.
fn files(folder: &str, end: &str) -> Vec<(PathBuf, String)> {
    let top = repo().join(folder);
    let (mut files, mut folders) = (Vec::new(), vec![top.clone()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.to_str().unwrap().ends_with(end) {
                let text = fs::read_to_string(&path).unwrap();
                files.push((path.strip_prefix(&top).unwrap().to_owned(), text));
            }
        }
    }
    files
}

/// The names in Rust or Lean code, without those that only a comment has.
fn names(code: &str) -> BTreeSet<&str> {
    let code = code.lines().map(|line| {
        let line = line.split("//").next().unwrap();
        line.split("-- ").next().unwrap()
    });
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    code.flat_map(|line| line.split(move |c| !is_part(c)))
        .collect()
}

/// The public functions in this file of `rules`, and the proofs with Kani at its end.
fn split(text: &str) -> (Vec<&str>, &str) {
    let (code, proofs) = text.split_once("\nmod proofs {").unwrap_or((text, ""));
    let functions = code.lines().filter_map(|line| {
        let line = line.trim_start().strip_prefix("pub ")?;
        let line = line.strip_prefix("const ").unwrap_or(line);
        line.strip_prefix("fn ")?.split(['(', '<']).next()
    });
    (functions.collect(), proofs)
}

/// The public functions of `rules` that no proof names, as `effects::was_away`. A proof counts if it is
/// about their module, or names that too. `rust` are the files of `rules/src`, `lean` those of
/// `rules/proofs/Claims`, and `pairs` those that `equal.sh` proves, which are about no module.
fn unproved(
    rust: &[(PathBuf, String)],
    lean: &[(PathBuf, String)],
    pairs: &[(PathBuf, String)],
) -> BTreeSet<String> {
    let module = |file: &PathBuf| {
        let file = file.with_extension("");
        file.iter().next().unwrap().to_str().unwrap().to_owned()
    };
    let is_proofs = |file: &PathBuf| file.ends_with("proofs.rs");
    let kani = rust.iter().map(|(file, text)| {
        let text = if is_proofs(file) { text } else { split(text).1 };
        (module(file), names(text))
    });
    let lean = lean.iter().flat_map(|(_, text)| {
        let about = text
            .lines()
            .filter_map(|line| line.strip_prefix("namespace rules."));
        about.map(|module| (module.to_owned(), names(text)))
    });
    let pairs = pairs.iter().map(|(_, text)| (String::new(), names(text)));
    let proofs: Vec<(String, BTreeSet<&str>)> = kani.chain(lean).chain(pairs).collect();
    let mut bare = BTreeSet::new();
    for (file, text) in rust.iter().filter(|(file, _)| !is_proofs(file)) {
        let module = module(file);
        let near = proofs
            .iter()
            .filter(|(about, names)| *about == module || names.contains(&module[..]));
        let near: Vec<_> = near.map(|(_, names)| names).collect();
        let functions = split(text).0.into_iter();
        let functions = functions.filter(|name| !near.iter().any(|names| names.contains(name)));
        bare.extend(functions.map(|name| format!("{module}::{name}")));
    }
    bare
}

/// What stands in `rules` is there to be proved. The few that no proof names are in `unproved.tsv`, each
/// with the reason, and a new one needs a proof. Whoever proves one of them takes it off the list.
#[test]
fn whatever_is_in_rules_has_a_proof() {
    let read = |name| fs::read_to_string(repo().join("conformance").join(name)).unwrap();
    let (list, evidence) = (read("unproved.tsv"), read("evidence.tsv"));
    let mut lines = list.lines();
    assert_eq!(lines.next(), Some("function\twhy"));
    let listed: BTreeSet<String> = lines
        .map(|line| match line.split_once('\t') {
            Some((name, why)) if !why.is_empty() => {
                // A reason goes with the test or the proof that it names.
                let named = why.split('`').skip(1).step_by(2);
                for other in named.filter(|name| name.contains("::")) {
                    assert!(
                        evidence.contains(&format!("\t{other}\t")),
                        "{other} is gone: {line:?}"
                    );
                }
                name.to_owned()
            }
            _ => panic!("{line:?} has no reason"),
        })
        .collect();
    let (rust, lean, mut pairs) = (
        files("rules/src", ".rs"),
        files("rules/proofs/Claims", ".lean"),
        files("conformance/equal/src", ".rs"),
    );
    // The tool that cuts the C++ text out is there too.
    pairs.retain(|(_, text)| text.contains("#[kani::proof]"));
    let bare = unproved(&rust, &lean, &pairs);
    let new: Vec<_> = bare.difference(&listed).collect();
    assert!(new.is_empty(), "no proof names these: {new:?}");
    let done: Vec<_> = listed.difference(&bare).collect();
    assert!(
        done.is_empty(),
        "take these off conformance/unproved.tsv: {done:?}"
    );

    // The same check, of what it has to notice.
    let file = |name: &str, text: &str| (PathBuf::from(name), text.to_owned());
    let rust = [
        file(
            "a.rs",
            "impl A {\n    pub fn one(self) {}\n    pub const fn two() {}\n    fn own() {}\n}\n\
             pub fn three<T>() {}\n#[cfg(kani)]\nmod proofs {\n    // two\n    fn p() { one(); }\n}\n",
        ),
        file(
            "b/mod.rs",
            "pub fn four() {}\npub fn five() {}\npub fn one() {}\npub fn seven() {}\n",
        ),
        file("b/more.rs", "pub fn six() {}\n"),
        file("b/proofs.rs", "fn p() { more::six(); a::three(); }\n"),
    ];
    let lean = [file(
        "B.lean",
        "namespace rules.b\n-- five\ntheorem of_four : b.four = 4\n",
    )];
    // The second is about another `one`.
    let pairs = [
        file("seven.rs", "use rules::b::seven;\nfn p() { seven(); }\n"),
        file("one.rs", "use game::one;\nfn p() { one(); }\n"),
    ];
    let bare = unproved(&rust, &lean, &pairs);
    assert_eq!(
        bare.into_iter().collect::<Vec<_>>(),
        ["a::two", "b::five", "b::one"]
    );
}
