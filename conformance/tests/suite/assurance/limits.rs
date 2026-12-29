//! The guide describes the guarantees. It cannot grant one by changing its own table.
//! Each review names a particular execution and its control. For L5 and L6 both
//! sides of the proof belong to the same claim in the guide's proof table.

use super::{BTreeMap, BTreeSet, Kind, Need, REFINES, Row, level, lines};
use conformance::evidence::On;

pub(super) struct Review {
    owner: &'static str,
    reference: &'static str,
    goal: &'static str,
    comparison: &'static str,
    proof: &'static str,
    control: &'static str,
    open: &'static str,
}

pub(super) fn reviews() -> BTreeMap<&'static str, Review> {
    let mut found = BTreeMap::new();
    for line in include_str!("../../../guarantees.tsv").lines() {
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

impl Review {
    /// This is a ceiling. The ordinary checks for the level, including all the
    /// other proofs and the compiler refusals, must also succeed.
    fn ceiling(&self, row: &Row, text: &str, evidence: &[Need]) -> Option<u8> {
        let own = || evidence.iter().filter(|n| n.capability == row.capability);
        let mut linked = BTreeSet::new();
        for check in self.comparison.split(" + ") {
            let matching = own().any(|n| {
                matches!(n.kind, Kind::Live | Kind::Trace)
                    && n.outcome == "ok"
                    && check == format!("{}/{}/{}/{}", n.kind, n.on, n.id.source, n.id.name)
            });
            if !linked.insert(check) || !matching {
                return None;
            }
        }
        if let Some((source, claim)) = self.proof.split_once('/') {
            let refutation = match source {
                "kani" => "refuted".to_owned(),
                "lean" => format!("refuted({claim})"),
                _ => return None,
            };
            let proves = |name: &str, outcome: &str| {
                own().any(|n| {
                    n.kind == Kind::Proof
                        && n.on == On::Linux
                        && n.id.source == source
                        && n.id.name == name
                        && n.outcome == outcome
                })
            };
            let in_guide = lines::<4>(text)
                .into_iter()
                .any(|[id, positive, negative, _]| {
                    row.id == id
                        && positive.contains(&format!("`{claim}`"))
                        && negative.contains(&format!("`{}`", self.control))
                });
            if !in_guide || !proves(claim, "proved") || !proves(self.control, &refutation) {
                return None;
            }
            return Some(if source == "lean" && claim.ends_with(REFINES) {
                6
            } else {
                5
            });
        }
        if self.proof != "-" {
            return None;
        }
        if self.control == "-" {
            return Some(0);
        }
        own().filter(|n| n.on == On::Any).find_map(|n| {
            let choice = format!("{}/{}", n.id.source, n.id.name);
            match n.kind {
                Kind::Refused
                    if n.id.source.starts_with("doc-tests of ")
                        && n.outcome == "ok"
                        && choice == self.control =>
                {
                    Some(4)
                }
                Kind::Model
                    if n.outcome.starts_with("invariant(")
                        && self.control == format!("{} {}", n.id, n.outcome) =>
                {
                    Some(3)
                }
                Kind::Live
                    if n.id.source == "web" && n.outcome == "ok" && choice == self.control =>
                {
                    Some(3)
                }
                _ => None,
            }
        })
    }

    pub(super) fn check(&self, row: &Row, text: &str, evidence: &[Need]) -> Result<(), String> {
        if !row.owner.split('`').any(|name| name == self.owner)
            || row.reference != self.reference
            || row.goal != self.goal
        {
            return Err("unreviewed owner, C++ coverage or goal".into());
        }
        let Some(limit) = self.ceiling(row, text, evidence) else {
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
        Ok(())
    }
}
