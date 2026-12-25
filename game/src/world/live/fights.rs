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
//! Somebody can hold whom they fight, as a shifter does with `bind`. That is a part of the two fights
//! and nothing of its own: whoever is held fights back, has nobody in their own grip, and is free as
//! soon as one of the two stops. The server keeps it in both of them, and each can be wrong.
//!
//! `spec/fights.spock` says what must hold, and conformance/ plays its steps in this world and in the
//! C++ server.

use rules::aims::{Aim, Aims, Beginning};
use rules::position::Position;

use super::super::number::Direction;
use super::arena::Id;
use super::rhythm::Rhythms;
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

/// Whoever fought somebody who has left, from the newest in the game to the oldest. They fight nobody
/// now, and stand. But whoever was berserk still is, and has read nothing of it:
/// [`fight::stop_all`](crate::fight::stop_all) takes these, and nothing else in the game does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use = "whoever was berserk still is: `fight::stop_all` takes these"]
pub struct Attackers(Vec<CharacterId>);

impl Attackers {
    /// To look at them alone.
    pub fn who(&self) -> &[CharacterId] {
        &self.0
    }

    pub(crate) fn into_each(self) -> impl Iterator<Item = CharacterId> {
        self.0.into_iter()
    }

    pub(super) fn and(mut self, others: Attackers) -> Attackers {
        self.0.extend(others.0);
        self
    }
}

/// What somebody does whose turn it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// They can strike the other one: both live and are in the same room, or both are in none.
    Strikes(CharacterId, CharacterId),
    /// The other one is somewhere else or dead. Whoever asked sees to it that they stop, for
    /// somebody may read something of that: `game::fight::stop`.
    Apart(CharacterId, CharacterId),
}

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Fights {
    fights: Aims,
    charges: Aims,
    /// Those who have attacked first, in no order.
    aggressors: Vec<CharacterId>,
    /// Those who hold whom they fight, in no order.
    holders: Vec<CharacterId>,
    /// Which way whoever charges goes, in no order.
    ways: Vec<(CharacterId, Direction)>,
    pub(super) rhythms: Rhythms,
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
        self.releases(who);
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
        Some(if lives && self.room_of(who) == self.room_of(whom) {
            Turn::Strikes(who, whom)
        } else {
            Turn::Apart(who, whom)
        })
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

    /// Somebody holds whom they fight from now on. False, and nothing has changed, if the other one
    /// does not fight back, or if one of the two holds somebody already.
    pub fn hold(&mut self, who: CharacterId) -> bool {
        let Some(whom) = self.opponent(who) else {
            return false;
        };
        let can = self.opponent(whom) == Some(who)
            && !self.fights.holders.contains(&who)
            && !self.fights.holders.contains(&whom);
        if can {
            self.fights.holders.push(who);
        }
        can
    }

    /// Whom somebody holds.
    pub fn captive(&self, who: CharacterId) -> Option<CharacterId> {
        let whom = self.opponent(who)?;
        self.fights.holders.contains(&who).then_some(whom)
    }

    /// Who holds somebody.
    pub fn captor(&self, whom: CharacterId) -> Option<CharacterId> {
        let who = self.opponent(whom)?;
        // Others may fight who holds somebody.
        (self.captive(who) == Some(whom)).then_some(who)
    }

    /// Whoever holds somebody lets them go, and whoever holds them does. They fight on.
    pub fn releases(&mut self, who: CharacterId) {
        let captor = self.captor(who);
        let holders = &mut self.fights.holders;
        holders.retain(|one| *one != who && Some(*one) != captor);
    }

    /// Whom somebody is going to charge.
    pub fn charged_by(&self, who: CharacterId) -> Option<CharacterId> {
        self.fights.charges.at(who.birth()).map(Id::new)
    }

    /// All who charge, and whom. Whoever began last is first.
    pub fn charges(&self) -> impl Iterator<Item = (CharacterId, CharacterId)> {
        pairs(self.fights.charges.all())
    }

    /// Somebody charges somebody in the next round, who is to be found this way, and nobody whom they
    /// meant to charge before.
    pub fn charge(
        &mut self,
        who: CharacterId,
        whom: CharacterId,
        way: Direction,
    ) -> Result<(), CannotAim> {
        self.both_live(who, whom)?;
        match self.fights.charges.begin(who.birth(), whom.birth()) {
            Beginning::Themselves => return Err(CannotAim::Themselves),
            Beginning::Busy => {
                self.fights.charges.turn_to(who.birth(), whom.birth());
            }
            Beginning::Begun => {}
        }
        self.fights.ways.retain(|(one, _)| *one != who);
        self.fights.ways.push((who, way));
        Ok(())
    }

    /// Which way somebody goes who charges.
    pub fn charges_to(&self, who: CharacterId) -> Option<Direction> {
        let mut ways = self.fights.ways.iter();
        ways.find(|(one, _)| *one == who).map(|(_, way)| *way)
    }

    /// Somebody charges nobody any more. Says whom they would have.
    pub fn stop_charge(&mut self, who: CharacterId) -> Option<CharacterId> {
        self.fights.ways.retain(|(one, _)| *one != who);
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

    /// The dead neither fight nor charge. If they fought, nothing is held against them any more, and
    /// they are not berserk.
    pub(super) fn disarm(&mut self, dead: CharacterId) {
        self.releases(dead);
        if self.fights.fights.stop(dead.birth()).is_some() {
            self.acquit(dead);
            if let Some(mut effects) = self.effects_mut(dead) {
                effects.calm_down();
            }
        }
        self.stop_charge(dead);
    }

    /// Nobody fights or charges who is gone. Says who did fight them, from the newest in the game to
    /// the oldest, as the server goes through all: they stand now.
    pub(super) fn forget_opponent(&mut self, gone: CharacterId) -> Attackers {
        self.disarm(gone);
        self.acquit(gone);
        self.fights.rhythms.forget(gone);
        self.is_let_alone(gone)
    }

    /// Nobody fights them any more, or is on the way to. Says who did fight them.
    pub(super) fn is_let_alone(&mut self, whom: CharacterId) -> Attackers {
        while let Some(who) = self.fights.charges.last_at(whom.birth()) {
            self.stop_charge(Id::new(who));
        }
        let attackers = self.attackers_by_age(whom);
        for who in &attackers {
            self.stop_fight(*who);
        }
        Attackers(attackers)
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
        let charge = pairs(self.fights.charges.all());
        let lost = charge.filter(|(who, _)| self.charges_to(*who).is_none());
        wrong.extend(lost.map(|(who, _)| format!("{who:?} charges nowhere")));
        if self.fights.ways.len() != self.fights.charges.len() {
            wrong.push("somebody goes somewhere and charges nobody".to_owned());
        }
        for who in &self.fights.holders {
            let whom = self.opponent(*who);
            let fights_back = whom.and_then(|whom| self.opponent(whom)) == Some(*who);
            if !fights_back || self.captor(*who).is_some() {
                wrong.push(format!("{who:?} holds {whom:?}"));
            }
        }
        wrong
    }
}
