//! Compare declarations only. Both tables must pass the usual single-revision checks first.
//! No amount of structural evidence decides whether a test really covers a new claim.

use super::{BTreeMap, BTreeSet, Claims, Kind, Need, Row, checked, fs, level, limits, repo};
use conformance::asked::Asked;
use conformance::evidence::{Id, On, from_inventory, needs};
use conformance::inventory;
use std::path::Path;

#[derive(Clone)]
struct Tables {
    text: String,
    review: String,
    evidence: Vec<Need>,
    implicit: Vec<Need>,
}

impl Tables {
    fn read(path: &Path) -> Self {
        let read = |file: &str| fs::read_to_string(path.join(file)).unwrap();
        let evidence = needs(&read("conformance/evidence.tsv")).unwrap();
        let inventory = inventory::parse(&read("conformance/inventory.tsv")).unwrap();
        Self {
            text: read("ASSURANCE.md"),
            review: read("conformance/guarantees.tsv"),
            implicit: from_inventory(&evidence, &inventory),
            evidence,
        }
    }

    fn claims(&self) -> Claims<'_> {
        checked(&self.text, &self.review, &self.evidence).unwrap()
    }

    fn requirements(&self) -> BTreeMap<&Id, &Need> {
        self.evidence
            .iter()
            .chain(&self.implicit)
            .map(|n| (&n.id, n))
            .collect()
    }
}

fn cpp(row: &Row) -> (Option<u8>, bool) {
    (row.now[0], !row.reference.ends_with(" part"))
}

fn rust(row: &Row) -> (Option<u8>, bool) {
    (row.now[1], !row.partial)
}

fn anchors<'a>(bound: &'a limits::Support) -> impl Iterator<Item = &'a Id> {
    bound
        .comparisons
        .iter()
        .chain(bound.controls.union(&bound.carried))
}

/// Only a separately reviewed checker can supply an entry. Each one freezes
/// both sides of `change`, independently of the files under review.
const REVIEWED: &[&str] = &[
    // A1 keeps its existing comparison and partial level. Require the decoded
    // fields and the C++ file comparison too, with the live character still open.
    include_str!("a1-save-fields.txt"),
    // A8 keeps the login trace and the Seat refusal. Require the admission
    // and ownership proofs, a fresh proof over interleaved histories and
    // its stale-controller counterexample together with the paired walks.
    include_str!("a8-control.txt"),
    // A8 L5 transition with fresh SessionControl theorem and purge-clearance refutation.
    include_str!("a8-l5.txt"),
];

fn statement(row: &Row, bound: &limits::Support) -> String {
    [
        row.claim,
        row.owner,
        row.goal,
        bound.proof,
        bound.refutation,
        bound.boundary,
    ]
    .into_iter()
    .chain(row.exhibits.iter().copied())
    .collect::<Vec<_>>()
    .join("\n")
}

/// Keep the actual rows, including the primary theorem and the roles of the
/// other controls. Also show uncited proofs and refusals in this capability
/// so adding another negative cannot leave the review unchanged.
fn change(id: &str, before: &Tables, after: &Tables) -> String {
    let mut out = String::new();
    for (side, tables) in [("before", before), ("after", after)] {
        out.push_str(&format!("{side} {id}\n"));
        let claims = tables.claims();
        let Some((row, bound)) = claims.get(id) else {
            continue;
        };
        for line in tables.text.lines() {
            if super::cells::<8>(line).is_some_and(|cells| cells[0] == id)
                || super::exhibit(line) == Some(id)
            {
                out.push_str(line);
                out.push('\n');
            }
        }
        let review = tables
            .review
            .lines()
            .find(|line| line.split_once('\t').is_some_and(|(key, _)| key == id))
            .unwrap();
        out.push_str(review);
        out.push('\n');
        let linked: BTreeSet<_> = anchors(bound).collect();
        for (key, need) in tables.requirements() {
            let role = if linked.contains(key) {
                "linked"
            } else if need.capability == row.capability
                && matches!(need.kind, Kind::Proof | Kind::Refused)
            {
                "other"
            } else {
                continue;
            };
            out.push_str(&format!(
                "{role}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                need.capability, need.kind, key.source, key.name, need.outcome, need.on
            ));
        }
    }
    out
}

/// Tests may compare just one step. The workflow retains every earlier identity,
/// including inventory entries that disappeared before the latest proposal.
struct Earlier {
    seen: BTreeSet<Id>,
    producers: Option<BTreeSet<String>>,
    preceding: BTreeMap<String, Vec<Grant>>,
    reviews: BTreeSet<String>,
}

/// Names present on the original first-parent history and absent at the
/// first reviewed revision. They confer no claims, producers or outcomes.
fn retired() -> BTreeSet<Id> {
    let path = repo().join("conformance/tests/suite/assurance/retired.tsv");
    assert_eq!(
        fs::metadata(&path).unwrap().len(),
        6722,
        "retired list size"
    );
    assert_eq!(
        conformance::evidence::rehearsal::digest(&path).unwrap(),
        "sha256:03427d9d7c87d8fd4d863eedd3ceb1b4c468aaff1f03b5766fea33a4a335b5a8",
        "retired list changed"
    );
    let text = fs::read_to_string(path).unwrap();
    let (header, rows) = text.split_once('\n').unwrap();
    let floor = header.strip_prefix("through\t").unwrap();
    let mut names = BTreeSet::new();
    for row in rows.lines() {
        let (source, name) = row.split_once('\t').unwrap();
        assert!(names.insert(Id {
            source: source.to_owned(),
            name: name.to_owned(),
        }));
    }
    println!("Reserved names retired through {floor}");
    names
}

impl Default for Earlier {
    fn default() -> Self {
        static NAMES: std::sync::LazyLock<BTreeSet<Id>> = std::sync::LazyLock::new(retired);
        Self {
            seen: (*NAMES).clone(),
            producers: None,
            preceding: BTreeMap::new(),
            reviews: REVIEWED.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

/// One result can have several obligations. A later review may require
/// it as a control even if the proof table already cites it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Comparison,
    Control,
    ProofTable,
}

/// Restore the earlier rating and its exact support. Keep obligations
/// accepted independently after the advance as well.
#[derive(Clone, PartialEq)]
struct Grant {
    reference: (Option<u8>, bool),
    implementation: (Option<u8>, bool),
    statement: String,
    checks: BTreeMap<(Id, Role), Need>,
}

fn grant(row: &Row, bound: &limits::Support, requirements: &BTreeMap<&Id, &Need>) -> Grant {
    let mut checks = BTreeMap::new();
    for (role, ids) in [
        (Role::Comparison, &bound.comparisons),
        (Role::Control, &bound.controls),
        (Role::ProofTable, &bound.carried),
    ] {
        for id in ids {
            checks.insert((id.clone(), role), (*requirements[id]).clone());
        }
    }
    Grant {
        reference: cpp(row),
        implementation: rust(row),
        statement: statement(row, bound),
        checks,
    }
}

fn unsupported(before: &Tables, after: &Tables) -> Vec<String> {
    compare(before, after, &mut Earlier::default())
}

fn compare(before: &Tables, after: &Tables, earlier: &mut Earlier) -> Vec<String> {
    let prior = before.requirements();
    earlier.seen.extend(prior.keys().copied().cloned());
    // Inventory alone can retire a name but cannot change a guarantee.
    if before.text == after.text
        && before.review == after.review
        && before.evidence == after.evidence
    {
        return Vec::new();
    }
    let old = before.claims();
    let next = after.requirements();
    let new = match checked(&after.text, &after.review, &after.evidence) {
        Ok(claims) => claims,
        Err(wrong) => {
            earlier.seen.extend(next.into_keys().cloned());
            return wrong;
        }
    };
    let mut preceding = earlier.preceding.clone();
    let mut wrong = Vec::new();
    // The candidate cannot introduce a result reader by citing it a step earlier.
    let producers = earlier.producers.get_or_insert_with(|| {
        old.values()
            .flat_map(|(_, bound)| &bound.comparisons)
            .map(|id| id.source.clone())
            .collect()
    });
    for &id in old.keys() {
        if !new.contains_key(id) {
            wrong.push(format!("{id}: dropped guarantee"));
        }
    }
    let mut links = BTreeMap::new();
    for (_, bound) in new.values() {
        for check in anchors(bound) {
            *links.entry(check).or_insert(0) += 1;
        }
    }
    for (id, (now, bound)) in &new {
        let reviewed = || earlier.reviews.contains(&change(id, before, after));
        let unreviewed = || format!("{id}: no exact scope review");
        let (reference, implementation) = if let Some((was, support)) = old.get(id) {
            if level(now.goal) < level(was.goal)
                || now.capability != was.capability
                || bound.owner != support.owner
            {
                wrong.push(format!("{id}: change of scope needs a separate review"));
                continue;
            }
            let closed =
                (support.boundary != "-" && bound.boundary == "-") || (now.reached && !was.reached);
            let reference = cpp(now) > cpp(was);
            let implementation = rust(now) > rust(was) || closed;
            let lower = cpp(now) < cpp(was)
                || rust(now) < rust(was)
                || (support.boundary == "-" && bound.boundary != "-");
            let previous = grant(was, support, &prior);
            let proposed = grant(now, bound, &next);
            let changed = previous != proposed;
            if reference || implementation {
                preceding
                    .entry((*id).to_owned())
                    .or_default()
                    .push(previous);
            } else if lower && let Some(past) = preceding.get_mut(*id) {
                if past.last() == Some(&proposed) {
                    past.pop();
                    continue;
                }
                past.clear();
            } else if let Some(past) = preceding.get_mut(*id)
                && !past.is_empty()
            {
                // A separate revision strengthened this guarantee at the same level.
                let mut added = proposed.checks;
                for check in previous.checks.keys() {
                    added.remove(check);
                }
                for earlier in past {
                    earlier.checks.extend(added.clone());
                }
            }
            // Check every revision, including one that only changes a requirement.
            let retained = |i: &Id| bound.controls.contains(i) || bound.carried.contains(i);
            if !support.comparisons.is_subset(&bound.comparisons)
                || !support.controls.union(&support.carried).all(retained)
                || anchors(support).any(|i| prior.get(i) != next.get(i))
            {
                wrong.push(format!("{id}: lost or changed prerequisite"));
                continue;
            }
            // The same grant identifies both an exact withdrawal and an
            // unchanged scope. Linking another result also changes that scope.
            if !reference && !implementation && changed && !reviewed() {
                wrong.push(unreviewed());
            }
            (reference, implementation)
        } else {
            (true, now.now[1].is_some())
        };
        if !reference && !implementation {
            continue;
        }

        // Reclassifying an ID, newly mentioning it or sharing the same addition
        // between two guarantees does not produce an independent observation.
        let fresh = |i: &Id| !prior.contains_key(i) && !earlier.seen.contains(i) && links[i] == 1;
        // A Mac-only result cannot be credited by the ordinary Linux evidence job.
        let observed = bound
            .comparisons
            .iter()
            .any(|i| fresh(i) && producers.contains(&i.source) && next[i].on != On::Macos);
        let supported = match now.now[1] {
            None | Some(3) => observed,
            Some(4) => bound
                .controls
                .iter()
                .any(|i| fresh(i) && next[i].kind == Kind::Refused),
            Some(5 | 6) => {
                // Both the primary claim and its own control, bound by limits.
                let fresh_proof = |i: &&Id| fresh(i) && next[*i].kind == Kind::Proof;
                bound.controls.iter().filter(fresh_proof).count() == 2
            }
            _ => false,
        };
        if (reference && !observed) || (implementation && !supported) {
            wrong.push(format!("{id}: no fresh support at the claimed level"));
        } else if !reviewed() {
            wrong.push(unreviewed());
        } else {
            println!("Matched the separate review for {id}");
        }
    }
    if wrong.is_empty() {
        earlier.preceding = preceding;
    } else {
        earlier.seen.extend(next.into_keys().cloned());
    }
    wrong
}

/// Only the reviewed checkout is compiled. CI supplies the successive versions
/// of the four declarations as ordinary data in first-parent order.
pub(super) fn requested() {
    let Some(dir) = Asked::AssuranceProposal.path() else {
        assert!(
            !Asked::AssurancePreceding.is_set() && !Asked::AssuranceStart.is_set(),
            "missing final proposal"
        );
        return;
    };
    let mut earlier = Earlier::default();
    let mut before = match Asked::AssuranceStart.path() {
        Some(start) => Tables::read(&start),
        None => Tables::read(repo()),
    };
    assert!(!before.claims().is_empty(), "empty starting authority");
    let mut count: usize = 0;
    if let Some(previous) = Asked::AssurancePreceding.path() {
        for path in std::env::split_paths(&previous) {
            count += 1;
            let next = Tables::read(&path);
            if compare(&before, &next, &mut earlier).is_empty() {
                before = next;
            } else {
                println!("Rejected transition {count}. Keeping the previous authority.");
            }
        }
    }
    let next = Tables::read(&dir);
    let wrong = compare(&before, &next, &mut earlier);
    assert!(wrong.is_empty(), "{wrong:?}");
    println!("Checked {} guarantee transitions", count + 1);
    println!("Compared proposed guarantees with the base");
}

// These in-memory examples never supply reviews to requested().
fn example(id: &str, before: &Tables, after: &Tables) -> Earlier {
    Earlier {
        reviews: BTreeSet::from([change(id, before, after)]),
        ..Earlier::default()
    }
}

pub(super) fn check_coordinated_edits() {
    // The first and last identities belong to the history too.
    let prior = Earlier::default();
    let seen = |source: &str, name: &str| {
        prior.seen.contains(&Id {
            source: source.to_owned(),
            name: name.to_owned(),
        })
    };
    assert!(
        seen(
            "doc-tests of game",
            "player::leave::leave - compile fail #1"
        ),
        "first retired result"
    );
    assert!(seen("tool", "lean"), "last retired result");
    assert_eq!(prior.seen.len(), 121, "retired result count");

    let base = Tables::read(repo());
    let mut next = base.clone();
    next.text.push_str("\nA prose correction.\n");
    assert!(unsupported(&base, &next).is_empty(), "wording correction");

    // An earlier change cannot silently release an anchor to use again later.
    let one = "live/any/suite/stories::a_god_sets_everything_by_hand";
    let other = "live/any/suite/stories::every_number_of_a_thing_is_changed_the_same";
    next.review = base.review.replace(one, other);
    let loss = ["B16: lost or changed prerequisite"];
    assert_eq!(unsupported(&base, &next), loss, "unlinked before promotion");

    let mut renamed = base.clone();
    renamed.review = renamed.review.replace(one, &one.replace("live/", "trace/"));
    let linked = renamed
        .evidence
        .iter_mut()
        .find(|n| n.id.name == "stories::a_god_sets_everything_by_hand")
        .unwrap();
    linked.kind = Kind::Trace;
    assert_eq!(unsupported(&base, &renamed), loss, "changed kind");

    // Even when two names both appear, neither one is a compiler refusal.
    next.review = base.review.replace(one, &format!("{one} + {other}"));
    let unreviewed = ["B16: no exact scope review"];
    assert_eq!(
        unsupported(&base, &next),
        unreviewed,
        "an extra comparison needs review"
    );
    let noted = next.clone();
    let row = next
        .text
        .lines()
        .find(|r| r.starts_with("| B16 |"))
        .unwrap();
    let done = row.replace("L4 part | L4 | 6 |", "L4 | L4 | done |");
    next.text = next.text.replace(row, &done);
    let row = next
        .review
        .lines()
        .find(|r| r.starts_with("B16\t"))
        .unwrap();
    let (claims, _) = row.rsplit_once('\t').unwrap();
    next.review = next.review.replace(row, &format!("{claims}\t-"));
    let missing = ["B16: no fresh support at the claimed level"];
    assert_eq!(unsupported(&base, &next), missing, "coordinated promotion");
    assert_eq!(unsupported(&noted, &next), missing, "credit the link again");

    assert_eq!(unsupported(&noted, &base), loss, "detached comparison");

    let mut observation = next.clone();
    let mut test = observation
        .evidence
        .iter()
        .find(|n| n.id.name == "stories::a_god_sets_everything_by_hand")
        .unwrap()
        .clone();
    test.id.name = "stories::another_comparison".to_owned();
    observation.evidence.push(test);
    observation.review = observation
        .review
        .replace(other, "live/any/suite/stories::another_comparison");
    assert_eq!(unsupported(&base, &observation), missing, "L3 for L4");

    // Keep the old control and supply another one on these in-memory copies.
    let refusal = "doc-tests of game/gods - compile fail #1";
    let name = "gods::setting_numbers - compile fail #1";
    let both = format!("{refusal} + doc-tests of game/{name}");
    next.review = next.review.replace(refusal, &both);
    let mut added = next
        .evidence
        .iter()
        .find(|n| n.id.name == "gods - compile fail #1")
        .unwrap()
        .clone();
    added.id.name = name.to_owned();
    next.evidence.push(added);
    assert_eq!(
        unsupported(&base, &next),
        unreviewed,
        "a new control cannot approve its own grade"
    );
    let mut reviewed = example("B16", &base, &next);
    assert!(
        compare(&base, &next, &mut reviewed).is_empty(),
        "new L4 control"
    );
    let mut again = next.clone();
    again.review = again.review.replace(&both, refusal);
    assert_eq!(
        unsupported(&next, &again),
        loss,
        "dropped the extra refusal"
    );

    let mut less = base.clone();
    less.text = less
        .text
        .replace("`savefile::read::exact_is_the_same_file`, ", "");
    let missing = ["A1: lost or changed prerequisite"];
    assert_eq!(unsupported(&base, &less), missing, "unlinked carried proof");

    let mut lower = base.clone();
    lower.text = lower.text.replace(
        "| `abilities` | L3 | L3 | L5 | 6 |",
        "| `abilities` | L3 | L3 | L3 | done |",
    );
    lower.review = lower.review.replace(
        "B19\tmonsters::abilities\tL3\tL5\t",
        "B19\tmonsters::abilities\tL3\tL3\t",
    );
    let review = ["B19: change of scope needs a separate review"];
    assert_eq!(unsupported(&base, &lower), review, "lowered target");

    reference_check(&base);
    same_grade(&base);

    let mut previous = example("B16", &base, &next);
    assert!(compare(&base, &next, &mut previous).is_empty());
    let mut swap = base.clone();
    swap.review = swap.review.replace(one, other);
    let downgrade = compare(&next, &swap, &mut previous);
    assert_eq!(downgrade, loss, "downgrade with different support");
    let undo = compare(&next, &base, &mut previous);
    assert!(undo.is_empty(), "restore earlier support");
    let missing = ["B16: no fresh support at the claimed level"];
    let reuse = compare(&base, &next, &mut previous);
    assert_eq!(reuse, missing, "recycled after revocation");

    // Grant the refusal first, and add another comparison in a later revision.
    // Withdrawing the grant must keep the independently added comparison.
    let mut first = next.clone();
    first.review = first.review.replace(&format!("{one} + {other}"), one);
    let mut later = example("B16", &base, &first);
    assert!(compare(&base, &first, &mut later).is_empty());
    later.reviews.insert(change("B16", &first, &next));
    assert!(compare(&first, &next, &mut later).is_empty());
    let loss_after = compare(&next, &base, &mut later);
    assert_eq!(loss_after, loss, "lost a separate comparison on withdrawal");
    let corrected = compare(&next, &noted, &mut later);
    assert!(corrected.is_empty(), "restore with the later comparison");

    let mut exact = example("B16", &base, &next);
    let mut enlarged = next.clone();
    enlarged.text = enlarged
        .text
        .replace("A number that a god sets", "Every number that anybody sets");
    let mut wording = base.clone();
    wording.text = wording
        .text
        .replace("A number that a god sets", "Every number that anybody sets");
    assert_eq!(
        unsupported(&base, &wording),
        unreviewed,
        "different claim at the same grade"
    );
    assert_eq!(
        compare(&base, &enlarged, &mut exact),
        unreviewed,
        "review is for the original claim"
    );
    assert_eq!(
        compare(&base, &next, &mut exact),
        missing,
        "a denied proposal still used its new identity"
    );
    let mut exact = example("B16", &base, &next);
    assert_eq!(
        compare(&noted, &next, &mut exact),
        unreviewed,
        "a different starting scope"
    );
    assert_eq!(
        compare(&next, &wording, &mut reviewed),
        loss,
        "withdrawal cannot change the prior claim"
    );

    // The second Lean control in the guide has its own required result.
    let other = "savefile::read::a_length_that_is_believed_is_noticed";
    let line = format!(
        "linked\tsaves\tproof\tlean\t{other}\trefuted(savefile::read::always_answers)\tlinux"
    );
    let both = change("A11", &base, &base);
    assert_eq!(
        both.lines().filter(|s| *s == line).count(),
        2,
        "an additional refutation belongs to the reviewed scope"
    );
    later_control(&base);
}

fn reference_check(base: &Tables) {
    // Raising the C++ level takes a new comparison. Naming an unused example,
    // or counting an implicit inventory entry a second time, is not enough.
    let mut next = base.clone();
    let old = "live/any/suite/telnet::arbitrary_bytes_are_safe";
    let cited = "live/any/suite/telnet::echo_follows_the_last_command";
    let claim = "| `client` | L3 part | - |";
    next.text = next.text.replace(claim, &claim.replace(" part", ""));
    next.review = next
        .review
        .replace("A10\teach reader\tL3 part\t", "A10\teach reader\tL3\t");
    next.review = next.review.replace(old, &format!("{old} + {cited}"));
    let missing = ["A10: no fresh support at the claimed level"];
    assert_eq!(unsupported(base, &next), missing, "unused L3 example");

    let new = "telnet::new_observation";
    next.review = next.review.replace(cited, &format!("live/any/suite/{new}"));
    let mut added = next
        .evidence
        .iter()
        .find(|n| n.id.name == "telnet::echo_follows_the_last_command")
        .unwrap()
        .clone();
    added.id.name = new.to_owned();
    next.evidence.push(added);
    let mut history = example("A10", base, &next);
    assert!(
        compare(base, &next, &mut history).is_empty(),
        "new C++ witness"
    );
    let mut conditional = next.clone();
    conditional.evidence.last_mut().unwrap().on = On::Macos;
    conditional.review = conditional.review.replace(
        &format!("live/any/suite/{new}"),
        &format!("live/macos/suite/{new}"),
    );
    assert_eq!(
        unsupported(base, &conditional),
        missing,
        "untested on Linux"
    );

    let mut listed = base.clone();
    let mut rows = inventory::list();
    let row = rows.iter_mut().find(|r| !r.evidence.is_empty()).unwrap();
    row.evidence.push(new.to_owned());
    listed.implicit = from_inventory(&listed.evidence, &rows);
    assert_eq!(unsupported(&listed, &next), missing, "inventory alias");

    // Listing a comparison, removing it and then restoring it in the ledger
    // cannot make the very same observation new a second time.
    let mut earlier = Earlier::default();
    assert!(compare(base, &listed, &mut earlier).is_empty());
    assert!(compare(&listed, base, &mut earlier).is_empty());
    let recycled = compare(base, &next, &mut earlier);
    assert_eq!(recycled, missing, "returned inventory alias");

    // A document can cite another program. That cannot make its results
    // independently admissible for promotions by the following change.
    let mut foreign = next.clone();
    foreign.evidence.last_mut().unwrap().id.source = "rehearsal".to_owned();
    foreign.review = foreign.review.replace(
        &format!("live/any/suite/{new}"),
        &format!("live/any/rehearsal/{new}"),
    );
    let mut cited = base.clone();
    let mut item = foreign.evidence.last().unwrap().clone();
    item.id.name = "earlier_example".to_owned();
    cited.evidence.push(item);
    cited.review = cited
        .review
        .replace(old, &format!("{old} + live/any/rehearsal/earlier_example"));
    foreign
        .evidence
        .push(cited.evidence.last().unwrap().clone());
    foreign.review = foreign
        .review
        .replace(old, &format!("{old} + live/any/rehearsal/earlier_example"));
    let mut earlier = example("A10", base, &cited);
    assert!(compare(base, &cited, &mut earlier).is_empty());
    let introduced = compare(&cited, &foreign, &mut earlier);
    assert_eq!(introduced, missing, "reader by citation");
}

fn same_grade(base: &Tables) {
    // All these results already exist. Whether they also support A11 is
    // a separate question, even with no change of level or primary theorem.
    let compiler = "nothing is kept that somebody could write: it reads a file and answers";
    for (from, to, why) in [
        (
            "| A11 | `savefile::read::always_answers`,",
            "| A11 | `savefile::read::always_answers`, `savefile::write::comes_back_as_it_was`, ",
            "extra proof",
        ),
        (
            "`savefile::proofs::a_sum_that_goes_round_is_no_place` |",
            "`savefile::proofs::a_sum_that_goes_round_is_no_place`, \
             `rules::install::proofs::a_swap_before_the_flush_is_noticed` |",
            "extra refutation",
        ),
        (
            compiler,
            "`text::Bounded - compile fail #1`",
            "compiler refusal",
        ),
        (
            compiler,
            "No control has been planned for this guarantee.",
            "compiler reason",
        ),
    ] {
        let mut next = base.clone();
        next.text = next.text.replace(from, to);
        assert_eq!(
            unsupported(base, &next),
            ["A11: no exact scope review"],
            "{why}"
        );
    }
}

fn later_control(base: &Tables) {
    // Restore a partial comparison after the compiler refusal already in
    // the proof table also became an explicit condition of the review.
    let mut partial = base.clone();
    partial.text = partial.text.replace(
        "| `saves` | L3 | L5 part | L5 | 2 |",
        "| `saves` | L3 part | L5 part | L5 | 2 |",
    );
    partial.review = partial
        .review
        .replace("A1\tsavefile\tL3\t", "A1\tsavefile\tL3 part\t");
    let other = "install::both_servers_go_on_from_each_other";
    partial.evidence.retain(|n| n.id.name != other);
    let mut whole = base.clone();
    let first = "live/any/suite/saves::generated_saves_are_exact";
    whole.review = whole
        .review
        .replace(first, &format!("{first} + live/linux/suite/{other}"));
    let also = |tables: &Tables| {
        let mut next = tables.clone();
        let lead = "savefile::write::a_part_that_is_forgotten_is_noticed";
        let added = "doc-tests of game/save::writable::Writable - compile fail #1";
        next.review = next.review.replace(lead, &format!("{lead} + {added}"));
        next
    };
    let mut history = example("A1", &partial, &whole);
    assert!(compare(&partial, &whole, &mut history).is_empty());
    let both = also(&whole);
    assert_eq!(
        compare(&whole, &both, &mut history),
        ["A1: no exact scope review"],
        "new role for the same compiler refusal"
    );
    history.reviews.insert(change("A1", &whole, &both));
    assert!(compare(&whole, &both, &mut history).is_empty());
    assert_eq!(
        compare(&both, &partial, &mut history),
        ["A1: lost or changed prerequisite"],
        "withdrawal lost a later role"
    );
    assert!(
        compare(&both, &also(&partial), &mut history).is_empty(),
        "withdrawal keeps the extra control"
    );
}
