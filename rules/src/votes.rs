//! Who has won a vote: `vote_update` in `src/act.obj1.c`.

/// As many as can be nominated.
pub const MOST_NOMINEES: usize = 100;

/// The most votes that somebody has, and how many have as many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lead {
    votes: u32,
    shared_by: u32,
}

impl Lead {
    #[must_use]
    pub fn shared_by(self) -> u32 {
        self.shared_by
    }
}

/// Add one of the at most 100 nominees to the count.
fn including(previous: Option<Lead>, count: u32) -> Lead {
    match previous {
        Some(lead) if count < lead.votes => lead,
        Some(lead) if count == lead.votes => Lead {
            votes: count,
            shared_by: lead.shared_by + 1,
        },
        _ => Lead {
            votes: count,
            shared_by: 1,
        },
    }
}

/// None for an empty or oversized ballot. If several share the lead, the game
/// draws a number between one and the number of leaders. See [`leader`].
#[must_use]
pub fn lead(totals: &[u32]) -> Option<Lead> {
    if totals.len() > MOST_NOMINEES {
        return None;
    }
    let mut lead = None;
    let mut at = 0;
    while at < totals.len() {
        lead = Some(including(lead, totals[at]));
        at += 1;
    }
    lead
}

/// The place of the one with this number of those who have so many votes, from 1 on. Nothing if there are not
/// so many.
#[must_use]
pub fn leader(totals: &[u32], lead: Lead, number: u32) -> Option<usize> {
    let mut left = number;
    let mut at = 0;
    while at < totals.len() {
        if totals[at] == lead.votes {
            if left == 1 {
                return Some(at);
            }
            left = left.saturating_sub(1);
        }
        at += 1;
    }
    None
}

/// For any votes of up to 5 nominees. Each round of a loop does the same, whoever came before.
#[cfg(kani)]
mod proofs {
    use super::*;

    const NOMINEES: usize = 5;

    type Finds = fn(&[u32], Lead, u32) -> Option<usize>;

    /// Each step of a full ballot, for any vote totals already counted.
    #[kani::proof]
    fn each_nominee_can_join_or_take_the_lead() {
        let next: u32 = kani::any();
        let votes: u32 = kani::any();
        let many: u32 = kani::any();
        kani::assume(many < MOST_NOMINEES as u32);
        let previous = (many > 0).then_some(Lead {
            votes,
            shared_by: many,
        });
        let result = including(previous, next);
        let highest = if many == 0 { next } else { votes.max(next) };
        let still_ahead = if highest == votes { many } else { 0 };
        assert_eq!(result.votes, highest);
        assert_eq!(result.shared_by(), still_ahead + u32::from(next == highest));
        assert!((1..=MOST_NOMINEES as u32).contains(&result.shared_by()));
        kani::cover!(result.shared_by() == MOST_NOMINEES as u32, "all tied");
        kani::cover!(many > 1 && result.shared_by() == 1, "one takes the lead");
        kani::cover!(previous == Some(result), "the lead stays unchanged");
    }

    /// Whoever has the most votes wins with exactly one of the numbers, and nobody else with any.
    fn chance_is_fair(finds: Finds) {
        let votes: [u32; NOMINEES] = kani::any();
        let many: usize = kani::any();
        kani::assume(many <= NOMINEES);
        let votes = &votes[..many];
        let Some(lead) = lead(votes) else {
            assert!(many == 0);
            return;
        };
        let one: usize = kani::any();
        kani::assume(one < many);
        assert!(votes[one] <= lead.votes);
        let mut wins = 0;
        let mut number = 1;
        while number <= NOMINEES as u32 {
            let found = finds(votes, lead, number);
            assert!(found.is_some() == (number <= lead.shared_by));
            if found == Some(one) {
                wins += 1;
            }
            number += 1;
        }
        assert!(wins == u32::from(votes[one] == lead.votes));
        kani::cover!(lead.shared_by == 1 && many == NOMINEES, "one has won");
        kani::cover!(
            lead.shared_by == 3 && many == NOMINEES,
            "three have as many"
        );
        kani::cover!(lead.votes == 0, "nobody has voted");
    }

    #[kani::proof]
    #[kani::unwind(7)]
    fn everybody_with_the_most_votes_has_one_chance() {
        chance_is_fair(leader);
    }

    /// As the C++ server did before patch 0386.
    #[kani::proof]
    #[kani::should_panic]
    #[kani::unwind(7)]
    fn a_tie_that_the_first_one_wins_is_noticed() {
        chance_is_fair(|votes, lead, number| {
            let first = leader(votes, lead, 1);
            if number <= lead.shared_by {
                first
            } else {
                None
            }
        });
    }
}
