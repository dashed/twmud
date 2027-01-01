//! Whom somebody obeys, and who is in a group with whom. Each is one question, and all who want to
//! know ask it here: an order, a spell for the group, the reward for a kill, gold that is split.
//!
//! Who follows whom is not here but in [`places`](super::super::places). Being charmed and being in a
//! group both rest on that: whoever stops following is free, and in no group.

use super::super::places::CannotFollow;
use super::{CharacterId, Feeling, MonsterFlags, World};
use crate::effects::lasting::Effect;
use crate::world::flags::AffectFlags;

#[cfg(kani)]
mod proofs;

/// Those who hunt together: a leader, who follows nobody, and whoever they have taken in of those who
/// follow them. It is the same group for each of them.
///
/// Only a monster under a charm can be in the group of somebody who follows another one, and is in
/// none with that one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// They are a member themselves only if they took themselves in, too.
    pub leader: CharacterId,
    /// The leader first, and then the others, whoever followed last first.
    pub members: Vec<CharacterId>,
}

impl Group {
    pub fn has(&self, who: CharacterId) -> bool {
        self.members.contains(&who)
    }
}

/// Why somebody cannot take another into their group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotTakeIn {
    /// One of the two is not there any more.
    Gone,
    /// Whoever takes others in follows somebody.
    NoLeader,
    /// The other one does not follow them.
    NoFollower,
}

/// What makes somebody obey, and for how long.
#[derive(Clone, Copy, Debug)]
pub enum Charm {
    /// Until one of the two goes, or is told to: an animal, a pet that was bought, a guard that a zone
    /// brings.
    ForGood,
    /// As long as this lasts, too: a spell or a skill. It charms, whatever else it says.
    While(Effect),
}

impl Charm {
    /// A spell leaves a player's shape as wild as it was. Befriending an animal tames that
    /// body even when it is a shape.
    fn tamed(self, flags: MonsterFlags, player: bool) -> MonsterFlags {
        if player && matches!(self, Self::While(_)) {
            return flags;
        }
        let wild = MonsterFlags::AGGRESSIVE.with(MonsterFlags::META_AGG);
        flags.without(wild).with(MonsterFlags::SENTINEL)
    }
}

impl World {
    /// Whose orders somebody carries out: those of the leader who has charmed them, and nobody
    /// else's.
    ///
    /// Six kinds of monsters of the shipped world are charmed by their file, and follow nobody. They
    /// obey nobody then, but [are charmed](World::is_charmed) all the same.
    pub fn obeys(&self, who: CharacterId) -> Option<CharacterId> {
        self.leader(who).filter(|_| self.is_charmed(who))
    }

    /// Somebody under a charm, also one who follows nobody.
    pub fn is_charmed(&self, who: CharacterId) -> bool {
        self.has(who, AffectFlags::CHARM)
    }

    /// Whoever answers for what somebody does, in the end: their leader if they obey one, or that
    /// one's: `charm_master` in db.utility.c.
    pub fn answers_for(&self, who: CharacterId) -> CharacterId {
        let mut who = who;
        // There is no circle of those who follow, so this ends.
        while let Some(leader) = self.obeys(who) {
            who = leader;
        }
        who
    }

    /// The group that somebody is in. None if they are in none.
    ///
    /// They can be in the group of a leader who has not taken themselves in.
    pub fn group_of(&self, who: CharacterId) -> Option<Group> {
        if !self.is_member(who) {
            return None;
        }
        let leader = self.leader(who).unwrap_or(who);
        let all = [leader].into_iter().chain(self.followers(leader));
        Some(Group {
            leader,
            members: all.filter(|one| self.is_member(*one)).collect(),
        })
    }

    /// Whom somebody has in their group, and would not have any more if they followed somebody. It has
    /// no monster that obeys them: that one stays with them in whatever group they are.
    pub fn companions(&self, leader: CharacterId) -> Vec<CharacterId> {
        let is_player = |who| self.character(who).is_some_and(|is| is.is_player());
        let followers = self.followers(leader).filter(|who| self.is_member(*who));
        let companions = followers.filter(|who| is_player(*who) || !self.is_charmed(*who));
        companions.collect()
    }

    /// Whether two are of the same group, or the same: `in_group` in utility.c.
    pub fn are_grouped(&self, one: CharacterId, other: CharacterId) -> bool {
        one == other
            || (self.leader(one).is_some() || self.leader(other).is_some())
                && self.is_member(one)
                && self.is_member(other)
                && self.are_together(one, other)
    }

    /// Whether one of two follows the other, or both the same, or one rides the other: `is_following`
    /// in utility.c. Nobody is together with themselves.
    pub fn are_together(&self, one: CharacterId, other: CharacterId) -> bool {
        let (leader, others) = (self.leader(one), self.leader(other));
        one != other
            && (others == Some(one)
                || leader == Some(other)
                || (leader.is_some() && leader == others)
                || self.mount(one) == Some(other)
                || self.rider(one) == Some(other))
    }

    /// Somebody who leads takes a follower into the group, or themselves.
    pub fn take_in(&mut self, leader: CharacterId, who: CharacterId) -> Result<(), CannotTakeIn> {
        self.may_take_in(leader, who)?;
        self.binds(who, AffectFlags::GROUP);
        Ok(())
    }

    /// They are in no group any more, and follow whom they followed.
    pub fn put_out(&mut self, who: CharacterId) {
        self.leaves_group(who);
    }

    pub fn may_take_in(&self, leader: CharacterId, who: CharacterId) -> Result<(), CannotTakeIn> {
        if self.character(leader).is_none() || self.character(who).is_none() {
            return Err(CannotTakeIn::Gone);
        }
        if self.leader(leader).is_some() {
            return Err(CannotTakeIn::NoLeader);
        }
        match who == leader || self.leader(who) == Some(leader) {
            true => Ok(()),
            false => Err(CannotTakeIn::NoFollower),
        }
    }

    /// Whether one could follow this leader and obey. A monster does not while a player is in it.
    pub fn may_charm(&self, who: CharacterId, leader: CharacterId) -> Result<(), CannotFollow> {
        self.may_follow(who, leader)?;
        match self.is_borrowed(who) {
            true => Err(CannotFollow::Borrowed),
            false => Ok(()),
        }
    }

    /// Somebody follows this leader from now on, and obeys. Says whom they followed.
    /// A monster that is charmed by a spell or a skill no longer hates its leader.
    pub fn charm(
        &mut self,
        who: CharacterId,
        leader: CharacterId,
        charm: Charm,
    ) -> Result<Option<CharacterId>, CannotFollow> {
        self.may_charm(who, leader)?;
        let before = self.follow(who, leader)?;
        match charm {
            Charm::ForGood => self.binds(who, AffectFlags::CHARM),
            Charm::While(mut effect) => {
                effect.change.flags |= AffectFlags::CHARM.0.cast_signed();
                let mut effects = self.effects_mut(who).ok_or(CannotFollow::Gone)?;
                effects.begin_charm(effect);
                // `MakeCharmed`: a monster does not hate its new leader any more. It may still fear them.
                if self.character(who).is_some_and(|is| !is.is_player()) {
                    self.stops_feeling(Feeling::Hate, who, leader);
                }
            }
        }
        Ok(before)
    }

    /// The new follower stays where it is unless led away, and no longer attacks whom it meets.
    pub fn becomes_tame(&mut self, who: CharacterId, charm: Charm) {
        if let Some(who) = self.characters.get_mut(who) {
            who.traits.flags = charm.tamed(who.traits.flags, who.is_player());
        }
    }

    /// A monster no longer attacks whomever it meets, by itself or with others of its kind.
    pub fn calms_down(&mut self, who: CharacterId) {
        if let Some(who) = self.characters.get_mut(who) {
            who.traits.flags = who.traits.flags.without(MonsterFlags::AGGRESSIVE);
        }
    }

    fn is_member(&self, who: CharacterId) -> bool {
        self.has(who, AffectFlags::GROUP)
    }

    fn has(&self, who: CharacterId, flag: AffectFlags) -> bool {
        let flags = self.flags_of(who);
        flags.is_some_and(|flags| flags.affected.has(flag))
    }
}
