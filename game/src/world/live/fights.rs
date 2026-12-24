//! Who fights and who charges whom.
//!
//! The C++ server keeps whom somebody fights in them, a list of all who fight, and in the other one
//! how many attack them. Here it is written down once, in an [`Aims`], which has the rules: each
//! fights one or nobody, and whoever began last strikes first. A round is part of it, so that
//! nobody has two turns in one or is passed over, whoever begins, stops, dies or leaves while it goes
//! on.
//!
//! The dead fight nobody, and nobody fights who is gone. Somebody can still aim at the dead, until
//! there is a corpse, and at who went to another room: until their next turn, which ends such a
//! fight ([`Turn::Apart`]).
//!
//! `spec/fights.spock` says what must hold, and conformance/ plays its steps in this world and in the
//! C++ server.

use rules::aims::{Aim, Aims, Beginning};
use rules::position::Position;

use super::arena::Id;
use super::{CharacterId, World};

/// Why somebody does not begin to fight or to charge. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotAim {
    /// One of the two is not there any more.
    Gone,
    /// One of the two is dead.
    Dead,
    /// Nobody fights themselves.
    Themselves,
    /// They fight somebody already, and have to stop first.
    Fighting,
    /// They lie there with their wounds.
    Down,
}

/// What somebody does whose turn it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// They can strike the other one: both live and are in the same room, or both are in none.
    Strikes(CharacterId, CharacterId),
    /// The other one is somewhere else or dead, so they have stopped.
    Apart(CharacterId, CharacterId),
}

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Fights {
    fights: Aims,
    charges: Aims,
    /// Those who have attacked first, in no order.
    aggressors: Vec<CharacterId>,
}

/// Who aims at whom, from the last who began to the first.
fn pairs(aims: &[Aim]) -> impl Iterator<Item = (CharacterId, CharacterId)> {
    let pair = |aim: &Aim| (Id::new(aim.who()), Id::new(aim.at()));
    aims.iter().rev().map(pair)
}

impl World {
    /// Whom somebody fights.
    pub fn opponent(&self, who: CharacterId) -> Option<CharacterId> {
        self.fights.fights.at(who.birth()).map(Id::new)
    }

    /// All who fight, and whom. Whoever began last is first.
    pub fn fights(&self) -> impl Iterator<Item = (CharacterId, CharacterId)> {
        pairs(self.fights.fights.all())
    }

    /// Those who fight somebody. Whoever began last is first.
    pub fn attackers(&self, whom: CharacterId) -> impl Iterator<Item = CharacterId> {
        let at = self.fights().filter(move |(_, other)| *other == whom);
        at.map(|(who, _)| who)
    }

    /// Somebody begins to fight somebody. They have a turn from the next round on, before all who
    /// began earlier.
    pub fn start_fight(&mut self, who: CharacterId, whom: CharacterId) -> Result<(), CannotAim> {
        self.both_live(who, whom)?;
        match self.fights.fights.begin(who.birth(), whom.birth()) {
            Beginning::Themselves => return Err(CannotAim::Themselves),
            Beginning::Busy => return Err(CannotAim::Fighting),
            Beginning::Begun => {}
        }
        if !self.take_position(who, Position::Fighting) {
            self.fights.fights.stop(who.birth());
            return Err(CannotAim::Down);
        }
        Ok(())
    }

    /// Somebody fights nobody any more, and stands or sits on their mount, unless their wounds do not
    /// let them. Nothing is held against them any more. Says whom they fought. Whoever fights nobody
    /// stays as they are.
    pub fn stop_fight(&mut self, who: CharacterId) -> Option<CharacterId> {
        self.acquit(who);
        let whom = self.fights.fights.stop(who.birth())?;
        self.get_up(who);
        Some(Id::new(whom))
    }

    /// They stand or sit on their mount, unless their wounds do not let them.
    pub fn get_up(&mut self, who: CharacterId) {
        let up = match self.mount(who) {
            Some(_) => Position::Mounted,
            None => Position::Standing,
        };
        self.take_position(who, up);
    }

    /// All who fight have one turn from now on: [`World::next_turn`].
    pub fn start_round(&mut self) {
        self.fights.fights.start_round();
    }

    /// Whoever strikes next in this round. None if all have had their turn.
    pub fn next_turn(&mut self) -> Option<Turn> {
        let aim = self.fights.fights.next_turn()?;
        let (who, whom) = (Id::new(aim.who()), Id::new(aim.at()));
        let lives = self
            .character(whom)
            .is_some_and(|one| !one.life().is_dead());
        if lives && self.room_of(who) == self.room_of(whom) {
            return Some(Turn::Strikes(who, whom));
        }
        self.stop_fight(who);
        Some(Turn::Apart(who, whom))
    }

    /// Those who have not had their turn in this round. Whoever is next is first.
    pub fn waiting(&self) -> impl Iterator<Item = CharacterId> {
        pairs(self.fights.fights.waiting()).map(|(who, _)| who)
    }

    /// Somebody attacks somebody. If the other one has not attacked first, they have. That lasts until
    /// they stop fighting or leave: `ACT_PATTACK`.
    pub fn accuse(&mut self, who: CharacterId, whom: CharacterId) {
        let known = self.is_aggressor(whom) || self.is_aggressor(who);
        if !known && self.character(who).is_some() {
            self.fights.aggressors.push(who);
        }
    }

    /// Whether they are the one who attacked first.
    pub fn is_aggressor(&self, who: CharacterId) -> bool {
        self.fights.aggressors.contains(&who)
    }

    /// Nothing is held against them any more.
    fn acquit(&mut self, who: CharacterId) {
        self.fights.aggressors.retain(|one| *one != who);
    }

    /// Whom somebody is going to charge.
    pub fn charged_by(&self, who: CharacterId) -> Option<CharacterId> {
        self.fights.charges.at(who.birth()).map(Id::new)
    }

    /// All who charge, and whom. Whoever began last is first.
    pub fn charges(&self) -> impl Iterator<Item = (CharacterId, CharacterId)> {
        pairs(self.fights.charges.all())
    }

    /// Somebody charges somebody in the next round, and nobody whom they meant to charge before.
    pub fn charge(&mut self, who: CharacterId, whom: CharacterId) -> Result<(), CannotAim> {
        self.both_live(who, whom)?;
        let (who, whom) = (who.birth(), whom.birth());
        match self.fights.charges.begin(who, whom) {
            Beginning::Themselves => return Err(CannotAim::Themselves),
            Beginning::Busy => {
                self.fights.charges.turn_to(who, whom);
            }
            Beginning::Begun => {}
        }
        Ok(())
    }

    /// Somebody charges nobody any more. Says whom they would have.
    pub fn stop_charge(&mut self, who: CharacterId) -> Option<CharacterId> {
        self.fights.charges.stop(who.birth()).map(Id::new)
    }

    /// All who charge do so from now on: [`World::next_charger`].
    pub fn start_charges(&mut self) {
        self.fights.charges.start_round();
    }

    /// Whoever charges next. They still do: on the way they may die, or the other one may leave, so
    /// ask [`World::stop_charge`] for whom they meet.
    pub fn next_charger(&mut self) -> Option<CharacterId> {
        let aim = self.fights.charges.next_turn()?;
        Some(Id::new(aim.who()))
    }

    /// Those who have not charged yet, since [`World::start_charges`]. Whoever is next is first.
    pub fn waiting_to_charge(&self) -> impl Iterator<Item = CharacterId> {
        pairs(self.fights.charges.waiting()).map(|(who, _)| who)
    }

    /// What the rules for who aims at whom cannot know.
    fn both_live(&self, who: CharacterId, whom: CharacterId) -> Result<(), CannotAim> {
        for one in [who, whom] {
            let one = self.character(one).ok_or(CannotAim::Gone)?;
            if one.life().is_dead() {
                return Err(CannotAim::Dead);
            }
        }
        Ok(())
    }

    /// Somebody goes on fighting in another body, and whoever fights them fights that one, from the
    /// newest in the game to the oldest: `trans_fights` in act.wizard.c.
    pub(super) fn fights_go_along(&mut self, from: CharacterId, to: CharacterId) {
        // Whoever cannot begin has stopped, as in the C++ server.
        if let Some(whom) = self.stop_fight(from) {
            let _ = self.start_fight(to, whom);
        }
        for who in self.attackers_by_age(from) {
            self.stop_fight(who);
            let _ = self.start_fight(who, to);
        }
    }

    /// Those who fight somebody, from the newest in the game to the oldest.
    fn attackers_by_age(&self, whom: CharacterId) -> Vec<CharacterId> {
        let mut attackers: Vec<CharacterId> = self.attackers(whom).collect();
        attackers.sort_unstable_by(|one, other| other.cmp(one));
        attackers
    }

    /// The dead neither fight nor charge.
    pub(super) fn disarm(&mut self, dead: CharacterId) {
        self.fights.fights.stop(dead.birth());
        self.fights.charges.stop(dead.birth());
    }

    /// Nobody fights or charges who is gone. Says who did fight them, from the newest in the game to
    /// the oldest, as the server goes through all: they stand now.
    pub(super) fn forget_opponent(&mut self, gone: CharacterId) -> Vec<CharacterId> {
        self.disarm(gone);
        self.acquit(gone);
        while let Some(who) = self.fights.charges.last_at(gone.birth()) {
            self.fights.charges.stop(who);
        }
        let attackers = self.attackers_by_age(gone);
        for who in &attackers {
            self.stop_fight(*who);
        }
        attackers
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_fights(&self) -> Vec<String> {
        let lives = |id| self.character(id).is_some_and(|one| !one.life().is_dead());
        let is_there = |id| self.character(id).is_some();
        let mut wrong = Vec::new();
        for (what, aims) in [
            ("fights", &self.fights.fights),
            ("charges", &self.fights.charges),
        ] {
            let bad = pairs(aims.all()).filter(|(who, whom)| !lives(*who) || !is_there(*whom));
            wrong.extend(bad.map(|(who, whom)| format!("{who:?} {what} {whom:?}")));
        }
        let gone = (self.fights.aggressors.iter()).filter(|who| !is_there(**who));
        wrong.extend(gone.map(|who| format!("{who:?} has attacked first")));
        wrong
    }
}
