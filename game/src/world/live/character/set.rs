//! What a god sets by hand, whatever it was: `@set` in act.wizard.c, as patch 0393 has it. Whatever is set
//! here is what the game reckons with from then on. Everywhere else it changes by what somebody does.

use super::super::money::{Outside, Purse};
use super::super::{CharacterId, World};
use super::Who;
use super::player::{HOUSED, Rank};
use crate::class::{Class, ClassSet};
use crate::commands::Groups;
use crate::world::flags::MonsterFlags;
use rules::effects::numbers::{Numbers, Strength};

/// What a save says of whether it may be deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Delete = 1,
    Protect = 2,
    /// They lodge at an inn, which keeps what is theirs.
    Housed = HOUSED as isize,
}

impl World {
    /// So much experience, and never less than none.
    pub(crate) fn has_experience(&mut self, who: CharacterId, points: i32) {
        if let Some(who) = self.characters.get_mut(who) {
            who.life.has_experience(points);
        }
    }

    /// This level in a class. None is every class, also those that they do not have.
    pub(crate) fn has_level(&mut self, who: CharacterId, class: Option<Class>, level: u8) {
        if let Some(who) = self.characters.get_mut(who) {
            who.life.has_level(class, level);
        }
    }

    /// These classes, which is no more than what they are called: they learn nothing by it. What changes in
    /// a shape stays there when they return.
    pub(crate) fn has_classes(&mut self, who: CharacterId, classes: ClassSet) {
        match self.characters.get_mut(who).map(|is| &mut is.who) {
            Some(Who::Player(_, player)) => player.learned.classes = classes.0,
            Some(Who::Monster(monster) | Who::Shape(monster)) => monster.classes = classes,
            None => {}
        }
    }

    /// They can practice so often. Nothing for whoever is no player in their own body.
    pub(crate) fn has_practices(&mut self, who: CharacterId, practices: i8) {
        if let Some(Who::Player(_, player)) = self.characters.get_mut(who).map(|is| &mut is.who) {
            player.learned.practices = practices;
        }
    }

    /// They are seen like this from now on, with all that changes them at the moment. Their strength and
    /// their guild have doors of their own.
    pub(crate) fn is_seen_with(&mut self, who: CharacterId, change: impl FnOnce(&mut Numbers)) {
        if let Some(mut now) = self.numbers_of(who) {
            change(&mut now);
            self.is_seen_as(who, now);
        }
    }

    /// This is their own strength, and whatever changes it comes on top, as when they came into the game.
    pub(crate) fn has_strength(&mut self, who: CharacterId, strength: Strength) {
        if let Some(who) = self.characters.get_mut(who) {
            who.causes.own_mut().strength = strength;
        }
    }

    /// They seem to be in this guild, but for whoever wears a thing that says another one.
    pub(crate) fn seems_of_guild(&mut self, who: CharacterId, guild: i32) {
        if let Some(who) = self.characters.get_mut(who) {
            who.causes.own_mut().guild = guild;
        }
    }

    pub(crate) fn has_alignment(&mut self, who: CharacterId, alignment: i32) {
        if let Some(who) = self.characters.get_mut(who) {
            who.traits.alignment = alignment;
        }
    }

    /// They are of this race. A player has what it gives, and no longer what only the last one gave. A monster
    /// has the flags of its record, whatever its race is.
    pub(crate) fn is_of_race(&mut self, who: CharacterId, race: i16) {
        let Some(is) = self.characters.get_mut(who) else {
            return;
        };
        let had = is.own_flags();
        is.traits.race = race;
        if is.causes.are_flags_of_race() {
            let has = is.own_flags();
            is.causes.is_born_with(had, has);
        }
    }

    /// So much is in there. What there was more is gone, and what is missing is made. False if there is no
    /// such purse.
    pub(crate) fn has_gold(&mut self, purse: Purse, amount: u32) -> bool {
        // A waiting body has a record for Stat and Probe. The money
        // belongs to the shape until it comes back.
        if let Purse::Hand(who) = purse {
            let acting = self.has_theirs(who);
            if acting != who {
                let Some(Who::Shape(shape)) = self.characters.get_mut(acting).map(|c| &mut c.who)
                else {
                    return false;
                };
                shape.coins_in_store.sets_stored_coins(amount);
                return true;
            }
        }
        let Some(had) = self.gold_in(purse) else {
            return false;
        };
        let by = i64::from(amount) - had;
        let outside = Purse::Outside(Outside::New);
        let (from, to) = match by {
            ..0 => (purse, outside),
            _ => (outside, purse),
        };
        u32::try_from(by.unsigned_abs()).is_ok_and(|by| self.pay(from, to, by).is_ok())
    }

    /// Whether nobody can track them, from now on: the other way round than before.
    pub(crate) fn turns_trackless(&mut self, who: CharacterId) -> bool {
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        let flags = &mut who.traits.flags;
        let is_on = !flags.has(MonsterFlags::NOTRACK);
        *flags = match is_on {
            true => flags.with(MonsterFlags::NOTRACK),
            false => flags.without(MonsterFlags::NOTRACK),
        };
        is_on
    }

    /// A save has this mark from now on, or not any more: which of the two. None, and nothing changes, if it
    /// is protected and was to be deleted. Gaining protection or lodging clears a pending deletion.
    pub(crate) fn turns_mark(&mut self, who: CharacterId, mark: Mark) -> Option<bool> {
        let marks = &mut self.player_mut(who)?.account.deletion;
        let has = |marks: i16, mark: Mark| marks & mark as i16 != 0;
        if mark == Mark::Delete && has(*marks, Mark::Protect) {
            return None;
        }
        *marks ^= mark as i16;
        let is_on = has(*marks, mark);
        if is_on && mark != Mark::Delete {
            *marks &= !(Mark::Delete as i16);
        }
        Some(is_on)
    }

    /// A player is a god with so much trust, or none with 0. False, and nothing changes, for a monster and for
    /// whoever is in another shape: nobody is trusted there, and who sees whom rests on it.
    #[must_use = "the god reads whether they are"]
    pub(crate) fn is_trusted(&mut self, who: CharacterId, trust: i8) -> bool {
        let rank = self.own_rank(who);
        let is_player = rank.is_some();
        if let Some(rank) = rank {
            rank.trust = trust;
        }
        is_player
    }

    /// These groups of commands are theirs, and no others. As with trust, only a player in their own body has
    /// any.
    pub(crate) fn may_do(&mut self, who: CharacterId, groups: Groups) {
        if let Some(rank) = self.own_rank(who) {
            rank.god.commands = groups.0 as u32;
        }
    }

    /// They are this and nothing else, by its bit.
    pub(crate) fn has_office(&mut self, who: CharacterId, office: i32) {
        if let Some(rank) = self.own_rank(who) {
            rank.god.position = office;
        }
    }

    /// They are this as well from now on, or not any more if they were: which of the two.
    pub(crate) fn turns_office(&mut self, who: CharacterId, office: i32) -> bool {
        self.own_rank(who).is_some_and(|rank| {
            rank.god.position ^= office;
            rank.god.position & office != 0
        })
    }

    fn own_rank(&mut self, who: CharacterId) -> Option<&mut Rank> {
        match &mut self.characters.get_mut(who)?.who {
            Who::Player(_, player) => Some(&mut player.rank),
            _ => None,
        }
    }
}
