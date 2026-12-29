//! The guide describes the guarantees. It cannot grant one by changing its own table.
//! Each review names a particular execution and its control. For L5 and L6 both
//! sides of the proof belong to the same claim in the guide's proof table.

use super::{BTreeMap, BTreeSet, Kind, Need, REFINES, Row, level, lines};
use conformance::evidence::{Id, On};

pub(super) const CURRENT: &str = include_str!("../../../guarantees.tsv");

/// Only the identities that actually set the reviewed ceiling.
pub(super) struct Support<'a> {
    pub owner: &'a str,
    pub boundary: &'a str,
    pub proof: &'a str,
    pub refutation: &'a str,
    pub comparisons: BTreeSet<Id>,
    pub controls: BTreeSet<Id>,
    pub carried: BTreeSet<Id>,
}

pub(super) struct Review<'a> {
    owner: &'a str,
    reference: &'a str,
    goal: &'a str,
    comparison: &'a str,
    proof: &'a str,
    control: &'a str,
    open: &'a str,
}

pub(super) fn reviews(text: &str) -> BTreeMap<&str, Review<'_>> {
    let mut found = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = line.split('\t').collect();
        let [id, owner, reference, goal, comparison, proof, control, open]: [&str; 8] =
            fields.try_into().expect("eight columns in guarantees.tsv");
        let entry = Review {
            owner,
            reference,
            goal,
            comparison,
            proof,
            control,
            open,
        };
        assert!(found.insert(id, entry).is_none(), "{id}: duplicate review");
    }
    found
}

impl<'a> Review<'a> {
    /// This is a ceiling. The ordinary checks for the level, including all the
    /// other proofs and the compiler refusals, must also succeed.
    fn ceiling(
        &self,
        row: &Row,
        text: &str,
        evidence: &[Need],
        bound: &mut Support<'a>,
    ) -> Option<u8> {
        let own = || evidence.iter().filter(|n| n.capability == row.capability);
        for check in self.comparison.split(" + ") {
            let matching = own().find(|n| {
                matches!(n.kind, Kind::Live | Kind::Trace)
                    && n.outcome == "ok"
                    && check == format!("{}/{}/{}/{}", n.kind, n.on, n.id.source, n.id.name)
            })?;
            if !bound.comparisons.insert(matching.id.clone()) {
                return None;
            }
        }
        let mut controls = self.control.split(" + ");
        let mut ceiling = 0;
        if let Some((source, claim)) = self.proof.split_once('/') {
            let negative = controls.next()?;
            bound.refutation = negative;
            let refutation = match source {
                "kani" => "refuted".to_owned(),
                "lean" => format!("refuted({claim})"),
                _ => return None,
            };
            let proves = |name: &str, outcome: &str| {
                own().find(|n| {
                    n.kind == Kind::Proof
                        && n.on == On::Linux
                        && n.id.source == source
                        && n.id.name == name
                        && n.outcome == outcome
                })
            };
            let in_guide = lines::<4>(text)
                .into_iter()
                .any(|[id, positive, negatives, _]| {
                    row.id == id
                        && positive.contains(&format!("`{claim}`"))
                        && negatives.contains(&format!("`{negative}`"))
                });
            if !in_guide {
                return None;
            }
            for check in [proves(claim, "proved")?, proves(negative, &refutation)?] {
                bound.controls.insert(check.id.clone());
            }
            ceiling = if source == "lean" && claim.ends_with(REFINES) {
                6
            } else {
                5
            };
        } else if self.proof != "-" {
            return None;
        } else if self.control == "-" {
            return Some(0);
        }
        // Keep earlier controls when a guarantee gains another restriction or a proof.
        for control in controls {
            let (limit, check) = own().filter(|n| n.on == On::Any).find_map(|n| {
                let choice = format!("{}/{}", n.id.source, n.id.name);
                let limit = match n.kind {
                    Kind::Refused
                        if n.id.source.starts_with("doc-tests of ")
                            && n.outcome == "ok"
                            && choice == control =>
                    {
                        4
                    }
                    Kind::Model
                        if n.outcome.starts_with("invariant(")
                            && control == format!("{} {}", n.id, n.outcome) =>
                    {
                        3
                    }
                    Kind::Live
                        if n.id.source == "web" && n.outcome == "ok" && choice == control =>
                    {
                        3
                    }
                    _ => return None,
                };
                Some((limit, &n.id))
            })?;
            if bound.comparisons.contains(check) || !bound.controls.insert(check.clone()) {
                return None;
            }
            ceiling = ceiling.max(limit);
        }
        Some(ceiling)
    }

    pub(super) fn check(
        &self,
        row: &Row,
        text: &str,
        evidence: &[Need],
    ) -> Result<Support<'a>, String> {
        if !row.owner.split('`').any(|name| name == self.owner)
            || row.reference != self.reference
            || row.goal != self.goal
        {
            return Err("unreviewed owner, C++ coverage or goal".into());
        }
        let mut bound = Support {
            owner: self.owner,
            boundary: self.open,
            proof: self.proof,
            refutation: "",
            comparisons: BTreeSet::new(),
            controls: BTreeSet::new(),
            carried: BTreeSet::new(),
        };
        let Some(limit) = self.ceiling(row, text, evidence, &mut bound) else {
            return Err(format!(
                "missing comparison or control for {}",
                self.comparison
            ));
        };
        if row.now[1].unwrap_or(0) > limit {
            return Err(format!("the review goes only to L{limit}"));
        }
        if self.open.is_empty() {
            return Err("unreviewed boundary".into());
        }
        if self.open != "-" && !row.partial && row.now[1].is_some() {
            return Err(format!("still open: {}", self.open));
        }
        if level(self.goal).is_none() || self.goal.ends_with(" part") {
            return Err("no whole goal".into());
        }
        Ok(bound)
    }
}
