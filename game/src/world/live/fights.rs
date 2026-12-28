//! Who fights and who charges whom.
//!
//! The C++ server keeps whom somebody fights in them, a list of all who fight, and in the other one
//! how many attack them. Here it is written down once, in an [`Aims`], which has the rules: each
//! fights one or nobody, and whoever began last strikes first. A round is part of it, so that
//! nobody has two turns in one or is passed over, whoever begins, stops, dies or leaves while it goes
//! on. The server also has a number for how crowded a fight is. It can forget some of the
//! attackers after a Heroic Rescue. See [`Uncounted`].
//!
//! The dead fight nobody, and nobody fights who is gone. Somebody can still aim at the dead, until
//! there is a corpse, or at somebody in another room. Their next turn ends such a fight
//! ([`Turn::Apart`]) unless they spend it letting go of a hold.
//!
//! Somebody can hold whom they fight, as a shifter does with `bind`. That is a part of their fight and
//! nothing of its own: only one holds somebody, whoever is held has nobody in their own grip, and is free
//! as soon as one of the two stops. The server keeps it in both of them, and each can be wrong.
//!
//! `spec/fights.spock` says what must hold, and conformance/ plays its steps in this world and in the
//! C++ server.

use rules::aims::{Aim, Aims, Beginning};
use rules::position::Position;

use super::super::flags::MonsterFlags;
use super::super::number::Direction;
use super::arena::Id;
use super::rhythm::Rhythms;
use super::{CharacterId, World};

#[cfg(kani)]
mod proofs;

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
    /// The other one is somewhere else or dead. Whoever asked sees to it that they stop,
    /// or first spend this turn letting go of a hold.
    Apart(CharacterId, CharacterId),
}

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Fights {
    fights: Aims,
    charges: Aims,
    /// Those who hold whom they fight, in no order.
    holders: Vec<CharacterId>,
    /// Which way whoever charges goes, in no order.
    ways: Vec<(CharacterId, Direction)>,
    pub(super) rhythms: Rhythms,
    /// Only for those around whom more have fought than the server can count.
    uncounted: Vec<(CharacterId, Uncounted)>,
}

/// The server adds one up to 127, but takes one away for *every* stop, down to zero.
/// Thus after 128 have begun and one has stopped, 127 fight but only 126 count.
/// While nobody stops, the list alone and the last shortfall suffice.
#[derive(Clone, Copy, Debug, Default)]
struct Uncounted(usize);

impl Uncounted {
    const MOST: usize = i8::MAX as usize;

    fn counted(self, fighting: usize) -> usize {
        fighting.saturating_sub(self.0).min(Self::MOST)
    }

    /// A successful start just added one more than the counter can hold.
    fn too_many(self, now: usize) -> bool {
        now.saturating_sub(self.0) > Self::MOST
    }

    /// One was just removed from the list, so its old length fits.
    fn after_stop(self, left: usize) -> Self {
        let counted = self.counted(left + 1).saturating_sub(1);
        Self(left - counted)
    }
}

/// Who aims at whom, from the last who began to the first.
fn pairs(aims: &[Aim]) -> impl Iterator<Item = (CharacterId, CharacterId)> {
    let pair = |aim: &Aim| (Id::new(aim.who()), Id::new(aim.at()));
    aims.iter().rev().map(pair)
}

/// An explicit stop releases a hold even if the person has no opponent.
/// On death the server calls stop_fighting only for a combatant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Stop,
    Death,
}

impl Fights {
    fn attackers(&self, whom: CharacterId) -> impl Iterator<Item = CharacterId> {
        let all = pairs(self.fights.all());
        all.filter_map(move |(who, at)| (at == whom).then_some(who))
    }

    fn missed(&self, whom: CharacterId) -> Uncounted {
        self.uncounted
            .iter()
            .find_map(|(at, missed)| (*at == whom).then_some(*missed))
            .unwrap_or_default()
    }

    fn attacker_count(&self, whom: CharacterId) -> usize {
        self.missed(whom).counted(self.attackers(whom).count())
    }

    /// Whether this stop found a counter already at zero.
    fn one_fewer(&mut self, whom: CharacterId) -> bool {
        if self.fights.len() < Uncounted::MOST && self.uncounted.is_empty() {
            return false;
        }
        let left = self.attackers(whom).count();
        let before = self.missed(whom);
        let missed = before.after_stop(left);
        self.uncounted.retain(|(at, _)| *at != whom);
        if missed.0 != 0 {
            self.uncounted.push((whom, missed));
        }
        before.counted(left + 1) == 0
    }

    fn opponent(&self, who: CharacterId) -> Option<CharacterId> {
        self.fights.at(who.birth()).map(Id::new)
    }

    fn captor(&self, whom: CharacterId) -> Option<CharacterId> {
        let mut holders = self.holders.iter().copied();
        holders.find(|who| self.opponent(*who) == Some(whom))
    }

    fn releases(&mut self, who: CharacterId) {
        let captor = self.captor(who);
        self.holders
            .retain(|one| *one != who && Some(*one) != captor);
    }

    /// Whom they fought and whether the count was already zero. Also what they leave off,
    /// even on a stop without an opponent.
    fn stop(&mut self, who: CharacterId, end: End) -> (Option<(CharacterId, bool)>, MonsterFlags) {
        let whom = self.fights.stop(who.birth()).map(Id::new);
        let ended = whom.map(|at| (at, self.one_fewer(at)));
        let off = if end == End::Stop || whom.is_some() {
            self.releases(who);
            MonsterFlags::PATTACK
        } else {
            MonsterFlags::default()
        };
        (ended, off)
    }
}

impl World {
    /// Whom somebody fights.
    pub fn opponent(&self, who: CharacterId) -> Option<CharacterId> {
        self.fights.opponent(who)
    }

    /// All who fight, and whom. Whoever began last is first.
    pub fn fights(&self) -> impl Iterator<Item = (CharacterId, CharacterId)> {
        pairs(self.fights.fights.all())
    }

    /// Everyone who fights somebody, even if the server lost count. Whoever began last is first.
    pub fn attackers(&self, whom: CharacterId) -> impl Iterator<Item = CharacterId> {
        self.fights.attackers(whom)
    }

    /// What counts for a blow, spell or skill. For the people themselves see [`World::attackers`].
    pub fn attacker_count(&self, whom: CharacterId) -> usize {
        self.fights.attacker_count(whom)
    }

    /// Whether the last successful start at this target went past the counter.
    pub(crate) fn too_many_attackers(&self, whom: CharacterId) -> bool {
        self.fights.fights.len() > Uncounted::MOST
            && self
                .fights
                .missed(whom)
                .too_many(self.attackers(whom).count())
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
        self.stop_with_notice(who).map(|(whom, _)| whom)
    }

    /// The game must tell the gods about a stop when the count was already zero.
    pub(crate) fn stop_with_notice(&mut self, who: CharacterId) -> Option<(CharacterId, bool)> {
        let ended = self.finish_fight(who, End::Stop)?;
        self.get_up(who);
        Some(ended)
    }

    fn finish_fight(&mut self, who: CharacterId, end: End) -> Option<(CharacterId, bool)> {
        let (whom, off) = self.fights.stop(who, end);
        self.leaves_off(who, off);
        whom
    }

    /// They stand or sit on their mount, unless their wounds do not let them.
    pub fn get_up(&mut self, who: CharacterId) {
        let up = super::life::upright(self.mount(who).is_some());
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
        if !self.is_aggressor(whom) {
            self.takes_on(who, MonsterFlags::PATTACK);
        }
    }

    /// Whether they count as having attacked first. A monster can come with this mark.
    /// A program and a god read the same bit.
    pub fn is_aggressor(&self, who: CharacterId) -> bool {
        self.character(who)
            .is_some_and(|is| is.traits().flags.has(MonsterFlags::PATTACK))
    }

    /// Somebody holds whom they fight from now on, who may be too badly hurt to fight back. False, and
    /// nothing has changed, if they fight nobody, or if one of the two holds somebody already or is held.
    pub fn hold(&mut self, who: CharacterId) -> bool {
        let Some(whom) = self.opponent(who) else {
            return false;
        };
        let is_free = |one| !self.fights.holders.contains(&one) && self.captor(one).is_none();
        let can = is_free(who) && is_free(whom);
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
        self.fights.captor(whom)
    }

    /// Whoever holds somebody lets them go, and whoever holds them does. They fight on.
    pub fn releases(&mut self, who: CharacterId) {
        self.fights.releases(who);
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

    /// Those who fight somebody, from the newest in the game to the oldest.
    pub(crate) fn attackers_by_age(&self, whom: CharacterId) -> Vec<CharacterId> {
        let mut attackers: Vec<CharacterId> = self.attackers(whom).collect();
        attackers.sort_unstable_by(|one, other| other.cmp(one));
        attackers
    }

    /// The dead neither fight nor charge. If they fought, nothing is held against them any more, and
    /// they are not berserk.
    pub(super) fn disarm(&mut self, dead: CharacterId) -> bool {
        let stopped = self.finish_fight(dead, End::Death);
        if stopped.is_some()
            && let Some(mut effects) = self.effects_mut(dead)
        {
            effects.calm_down();
        }
        self.stop_charge(dead);
        stopped.is_some_and(|(_, too_few)| too_few)
    }

    /// The mark is gone from whoever comes out of the world.
    pub(super) fn disarm_leaver(&mut self, who: CharacterId) -> bool {
        let stopped = self.finish_fight(who, End::Stop);
        self.stop_charge(who);
        stopped.is_some_and(|(_, too_few)| too_few)
    }

    /// Nobody fights or charges who is gone. Says who did fight them, from the newest in the game to
    /// the oldest, as the server goes through all: they stand now.
    pub(super) fn forget_opponent(&mut self, gone: CharacterId) -> (Vec<CharacterId>, usize) {
        self.fights.rhythms.forget(gone);
        self.is_let_alone(gone)
    }

    /// Nobody fights them or is on the way to them. Says who did fight them and how many
    /// stops came after the count fell to zero.
    pub(super) fn is_let_alone(&mut self, whom: CharacterId) -> (Vec<CharacterId>, usize) {
        while let Some(who) = self.fights.charges.last_at(whom.birth()) {
            self.stop_charge(Id::new(who));
        }
        let attackers = self.attackers_by_age(whom);
        let mut too_few = 0;
        for who in &attackers {
            if let Some((_, true)) = self.stop_with_notice(*who) {
                too_few += 1;
            }
        }
        (attackers, too_few)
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
        for &(whom, missed) in &self.fights.uncounted {
            if missed.0 == 0 || missed.0 > self.attackers(whom).count() {
                wrong.push(format!("wrong number fighting {whom:?}"));
            }
        }
        let charge = pairs(self.fights.charges.all());
        let lost = charge.filter(|(who, _)| self.charges_to(*who).is_none());
        wrong.extend(lost.map(|(who, _)| format!("{who:?} charges nowhere")));
        if self.fights.ways.len() != self.fights.charges.len() {
            wrong.push("somebody goes somewhere and charges nobody".to_owned());
        }
        for who in &self.fights.holders {
            let whom = self.captive(*who);
            let is_the_only_one = whom.and_then(|whom| self.captor(whom)) == Some(*who);
            if !is_the_only_one || self.captor(*who).is_some() {
                wrong.push(format!("{who:?} holds {whom:?}"));
            }
        }
        wrong
    }
}
