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

/// Tests may compare just one step. The workflow retains every earlier identity,
/// including inventory entries that disappeared before the latest proposal.
struct Earlier {
    seen: BTreeSet<Id>,
    producers: Option<BTreeSet<String>>,
    preceding: BTreeMap<String, Vec<Grant>>,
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
        }
    }
}

/// Restore the earlier rating and its exact support. Keep obligations
/// accepted independently after the advance as well.
#[derive(Clone, PartialEq)]
struct Grant {
    reference: (Option<u8>, bool),
    implementation: (Option<u8>, bool),
    open: bool,
    checks: BTreeMap<Id, (bool, bool, Need)>,
}

fn grant(row: &Row, bound: &limits::Support, requirements: &BTreeMap<&Id, &Need>) -> Grant {
    Grant {
        reference: cpp(row),
        implementation: rust(row),
        open: bound.open,
        checks: anchors(bound)
            .map(|id| {
                let roles = (bound.comparisons.contains(id), bound.controls.contains(id));
                (id.clone(), (roles.0, roles.1, (*requirements[id]).clone()))
            })
            .collect(),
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
        let (reference, implementation) = if let Some((was, support)) = old.get(id) {
            if level(now.goal) < level(was.goal)
                || now.capability != was.capability
                || bound.owner != support.owner
            {
                wrong.push(format!("{id}: change of scope needs a separate review"));
                continue;
            }
            let closed = (support.open && !bound.open) || (now.reached && !was.reached);
            let reference = cpp(now) > cpp(was);
            let implementation = rust(now) > rust(was) || closed;
            let lower =
                cpp(now) < cpp(was) || rust(now) < rust(was) || (!support.open && bound.open);
            if reference || implementation {
                preceding
                    .entry((*id).to_owned())
                    .or_default()
                    .push(grant(was, support, &prior));
            } else if lower && let Some(past) = preceding.get_mut(*id) {
                if past.last() == Some(&grant(now, bound, &next)) {
                    past.pop();
                    continue;
                }
                past.clear();
            } else if let Some(past) = preceding.get_mut(*id)
                && !past.is_empty()
            {
                // A separate revision strengthened this guarantee at the same level.
                let mut added = grant(now, bound, &next).checks;
                for check in anchors(support) {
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
        } else {
            println!("{id}: review the relevance of the newly linked evidence");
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
    assert!(unsupported(&base, &next).is_empty(), "documented link");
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
    assert!(unsupported(&base, &next).is_empty(), "new L4 control");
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

    let mut previous = Earlier::default();
    assert!(compare(&base, &next, &mut previous).is_empty());
    let mut swap = base.clone();
    swap.review = swap.review.replace(one, other);
    let change = compare(&next, &swap, &mut previous);
    assert_eq!(change, loss, "downgrade with different support");
    let undo = compare(&next, &base, &mut previous);
    assert!(undo.is_empty(), "restore earlier support");
    let missing = ["B16: no fresh support at the claimed level"];
    let reuse = compare(&base, &next, &mut previous);
    assert_eq!(reuse, missing, "recycled after revocation");

    // Grant the refusal first, and add another comparison in a later revision.
    // Withdrawing the grant must keep the independently added comparison.
    let mut first = next.clone();
    first.review = first.review.replace(&format!("{one} + {other}"), one);
    let mut later = Earlier::default();
    assert!(compare(&base, &first, &mut later).is_empty());
    assert!(compare(&first, &next, &mut later).is_empty());
    let loss_after = compare(&next, &base, &mut later);
    assert_eq!(loss_after, loss, "lost a separate comparison on withdrawal");
    let corrected = compare(&next, &noted, &mut later);
    assert!(corrected.is_empty(), "restore with the later comparison");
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
    assert!(unsupported(base, &next).is_empty(), "new C++ witness");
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
    let mut earlier = Earlier::default();
    assert!(compare(base, &cited, &mut earlier).is_empty());
    let introduced = compare(&cited, &foreign, &mut earlier);
    assert_eq!(introduced, missing, "reader by citation");
}
