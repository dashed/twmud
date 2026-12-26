//! Whom gods have nominated for a hero, and who has voted: `hero_vote_data` in structs.h. [`crate::votes`] has
//! the commands, and what everybody reads.
//!
//! Each is here by their name, as whoever leaves the game and comes back has another body. So they have voted
//! once, and it is their own body that wins.

use rules::votes::{self, Lead, MOST_NOMINEES};

use super::World;
use crate::session::Name;

/// So many rounds does a vote take. The last one says who has won.
const ROUNDS: u8 = 5;

#[derive(Clone, Debug)]
pub(crate) struct Nominee {
    pub name: Name,
    pub votes: u32,
}

/// See the head of this module.
#[derive(Debug, Default)]
pub(crate) struct Election {
    /// The first who was nominated is the first.
    nominees: Vec<Nominee>,
    voters: Vec<Name>,
    /// Rounds left before the result. None while the vote is closed.
    rounds: Option<u8>,
}

/// Why somebody is not on the list. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CannotNominate {
    Already,
    /// There are [`MOST_NOMINEES`].
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CannotBegin {
    NobodyIsNominated,
    GoesOn,
}

/// Why a vote does not count. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CannotVote {
    /// There is no vote now.
    NotNow,
    HasVoted,
    ForOneself,
    NotNominated,
}

impl Election {
    pub(crate) fn nominees(&self) -> &[Nominee] {
        &self.nominees
    }

    pub(crate) fn goes_on(&self) -> bool {
        self.rounds.is_some()
    }

    /// How many have voted, also for somebody who is gone.
    pub(crate) fn voters(&self) -> usize {
        self.voters.len()
    }

    pub(crate) fn nominates(&mut self, player: Name) -> Result<(), CannotNominate> {
        if self.nominees.iter().any(|other| other.name == player) {
            return Err(CannotNominate::Already);
        }
        if self.nominees.len() >= MOST_NOMINEES {
            return Err(CannotNominate::Full);
        }
        self.nominees.push(Nominee {
            name: player,
            votes: 0,
        });
        Ok(())
    }

    pub(crate) fn begins(&mut self) -> Result<(), CannotBegin> {
        if self.nominees.is_empty() {
            return Err(CannotBegin::NobodyIsNominated);
        }
        if self.goes_on() {
            return Err(CannotBegin::GoesOn);
        }
        self.rounds = Some(ROUNDS);
        Ok(())
    }

    /// Whether they can still vote, whomever for.
    pub(crate) fn may_vote(&self, voter: &Name) -> Result<(), CannotVote> {
        match self.voters.contains(voter) {
            _ if !self.goes_on() => Err(CannotVote::NotNow),
            true => Err(CannotVote::HasVoted),
            false => Ok(()),
        }
    }

    pub(crate) fn votes(&mut self, voter: Name, whom: &Name) -> Result<(), CannotVote> {
        self.may_vote(&voter)?;
        let nominee = self.nominees.iter_mut().find(|one| one.name == *whom);
        let nominee = nominee.ok_or(CannotVote::NotNominated)?;
        if voter == *whom {
            return Err(CannotVote::ForOneself);
        }
        nominee.votes = nominee.votes.saturating_add(1);
        self.voters.push(voter);
        Ok(())
    }

    /// How many rounds remain after this one. Zero when the result is due.
    pub(crate) fn count_down(&mut self) -> Option<u8> {
        let rounds = self.rounds.as_mut()?;
        *rounds = rounds.saturating_sub(1);
        Some(*rounds)
    }

    fn has(&self) -> Vec<u32> {
        self.nominees.iter().map(|one| one.votes).collect()
    }

    /// None if nobody is nominated any more.
    pub(crate) fn lead(&self) -> Option<Lead> {
        votes::lead(&self.has())
    }

    /// The one with this number, from 1 on, of those who have the most votes.
    pub(crate) fn leader(&self, lead: Lead, number: u32) -> Option<&Name> {
        let at = votes::leader(&self.has(), lead, number)?;
        self.nominees.get(at).map(|one| &one.name)
    }

    /// This player is gone from the game, and wins nothing. Their own vote counts.
    pub(crate) fn is_left_by(&mut self, player: &Name) {
        self.nominees.retain(|one| one.name != *player);
    }

    /// Somebody has another name now, and it is still them.
    pub(super) fn is_called(&mut self, old: &Name, new: &Name) {
        let nominees = self.nominees.iter_mut().map(|one| &mut one.name);
        for name in nominees.chain(&mut self.voters).filter(|name| *name == old) {
            *name = new.clone();
        }
    }
}

impl World {
    pub(crate) fn election(&self) -> &Election {
        &self.election
    }

    pub(crate) fn election_mut(&mut self) -> &mut Election {
        &mut self.election
    }
}
