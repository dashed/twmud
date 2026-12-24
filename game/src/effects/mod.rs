//! What spells, potions, items and races do to a character while they last.
//!
//! Nothing here keeps what a character is like in the end. A flag is there because something gives
//! it: the race or the record of the monster, a worn item, an effect, or a skill or program that
//! set it by hand; and because nothing has taken it away since, as an attack does with
//! invisibility. A number is the character's own and what all of these add. So when one giver goes,
//! the others are still there, and to end something twice changes nothing.
//!
//! Where items are is not known here: whoever asks says what is worn, in [`Besides`].

pub mod change;
pub mod cuts;
pub mod lasting;
pub mod numbers;
pub mod race;
pub mod texts;
pub mod worn;

#[cfg(kani)]
mod proofs;

use change::{Change, Flags};
use lasting::{Effect, Joining, Lasts};

use crate::world::flags::AffectFlags;

/// One effect of one character, for its timer. No other effect of that character ever gets the
/// same, so a timer that comes too late finds nothing. Whoever logs in is another character, with
/// ids of their own: a timer needs the [`CharacterId`](crate::world::live::CharacterId), too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectId(u64);

/// In seconds.
const LONGEST_ABSENCE: i64 = 24 * 60 * 60;

/// What gives a character flags besides effects.
#[derive(Clone, Copy, Debug)]
pub struct Besides<'a> {
    /// The race of a player ([`race::flags`]), or the record of a monster.
    pub own: Flags,
    /// All that worn items change: [`worn::worn`].
    pub worn: &'a [Change],
}

/// What a character is under, besides what they are and wear.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// The newest first, as the server lists them.
    list: Vec<(EffectId, Effect)>,
    /// How many there ever were.
    came: u64,
    /// Set by a skill, a spell or a program, until something takes them away.
    by_hand: Flags,
    /// Taken away although something may still give them, until something gives them anew.
    held_down: Flags,
}

impl Effects {
    /// From the newest to the oldest.
    pub fn iter(&self) -> impl Iterator<Item = (EffectId, &Effect)> {
        self.list.iter().map(|(id, effect)| (*id, effect))
    }

    pub fn get(&self, id: EffectId) -> Option<&Effect> {
        self.iter().find(|(its, _)| *its == id).map(|(_, e)| e)
    }

    /// Whether a spell or skill has an effect: `affected_by_spell`.
    pub fn any_of(&self, of: i16) -> bool {
        self.list.iter().any(|(_, effect)| effect.of == of)
    }

    /// What all effects change.
    pub fn changes(&self) -> impl Iterator<Item = Change> {
        self.list.iter().map(|(_, effect)| effect.change)
    }

    // ---- Flags ----

    /// The flags that a character has now.
    pub fn flags(&self, besides: Besides) -> Flags {
        given(
            besides.own,
            self.changes().chain(besides.worn.iter().copied()),
        )
        .with(self.by_hand)
        .without(self.held_down)
    }

    /// A skill, a spell or a program sets flags.
    pub fn set(&mut self, flags: Flags) {
        self.by_hand = self.by_hand.with(flags);
        self.held_down = self.held_down.without(flags);
    }

    /// Something takes flags away, whatever gives them.
    pub fn clear(&mut self, flags: Flags) {
        self.by_hand = self.by_hand.without(flags);
        self.held_down = self.held_down.with(flags);
    }

    /// An item that changes this is put on. What it gives is there again, whatever took it away.
    pub fn put_on(&mut self, changes: impl IntoIterator<Item = Change>) {
        self.held_down = self.held_down.without(given(Flags::default(), changes));
    }

    /// A save takes off all that is worn and every effect, and puts them on again. So what they
    /// give is there again; what only the race gives stays away. `write_player` in db.player.c.
    pub fn saved(&mut self, worn: &[Change]) {
        let changes = self.changes().chain(worn.iter().copied());
        let again = given(Flags::default(), changes);
        self.held_down = self.held_down.without(again);
    }

    // ---- Effects ----

    /// A new one: `affect_to_char`.
    pub fn begin(&mut self, effect: Effect) -> EffectId {
        let id = EffectId(self.came);
        self.came += 1;
        self.put_on([effect.change]);
        self.list.insert(0, (id, effect));
        id
    }

    /// A new one, which is made one with the newest of the same spell that changes the same:
    /// `affect_join`. The hour of what comes out begins now.
    pub fn join(&mut self, effect: Effect, joining: Joining) -> EffectId {
        let same = |other: &Effect| other.of == effect.of && other.change.on == effect.change.on;
        let there = self.iter().find(|(_, other)| same(other));
        let there = there.map(|(id, other)| (id, *other));
        match there {
            Some((id, other)) => {
                self.end(id);
                self.begin(effect.joined(&other, joining))
            }
            None => self.begin(effect),
        }
    }

    /// Ends one. False if it is not there: it has ended before.
    pub fn end(&mut self, id: EffectId) -> bool {
        let before = self.list.len();
        self.list.retain(|(its, _)| *its != id);
        self.list.len() < before
    }

    /// Ends all of a spell or skill: `affect_from_char`.
    pub fn end_all_of(&mut self, of: i16) {
        self.list.retain(|(_, effect)| effect.of != of);
    }

    /// Ends all, as a death does.
    pub fn end_all(&mut self) {
        self.list.clear();
    }

    /// They follow nobody's will any more, nor anybody: what `stop_follower` ends.
    pub fn free(&mut self) {
        self.list.retain(|(_, effect)| !effect.charms());
        self.clear(Flags::affected(AffectFlags::CHARM));
        self.leave_group();
    }

    /// Whatever put them into a group, they are in none now.
    pub fn leave_group(&mut self) {
        self.clear(Flags::affected(AffectFlags::GROUP));
    }

    // ---- Saves ----

    /// What a save keeps, in its order: `putaffects` in db.player.c. Whatever costs mana ends when
    /// somebody leaves.
    pub fn kept(&self) -> impl Iterator<Item = Kept> {
        let kept = |effect: &&Effect| !matches!(effect.lasts, Lasts::Mana { .. });
        self.list
            .iter()
            .map(|(_, effect)| effect)
            .filter(kept)
            .map(|effect| Kept {
                of: effect.of,
                left: effect.left,
                // A save has 32 bits with a sign for both. No flag is above these.
                change: Change {
                    by: i64::from(effect.change.by as i32),
                    flags: i64::from(effect.change.flags as i32),
                    ..effect.change
                },
            })
    }

    /// What somebody is under who logs in with this save: `getaffects`. Each is there once, and the
    /// last of the save is the newest now. One whose last hour had begun is over. No flag is set by
    /// hand any more, and none is taken away.
    pub fn of_save(kept: impl IntoIterator<Item = Kept>) -> Effects {
        let mut effects = Effects::default();
        for Kept { of, left, change } in kept {
            if left != 0 {
                effects.begin(Effect {
                    of,
                    left,
                    change,
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
        }
        effects
    }

    /// Whoever was not in the game for 24 hours, by the clock, is under nothing any more: what
    /// interpreter.c does after a login. `away` is in seconds.
    pub fn was_away(&mut self, away: i64) {
        if away >= LONGEST_ABSENCE {
            self.end_all();
        }
    }

    // ---- Time ----

    /// An hour or a round has made this of it.
    pub(crate) fn passed(&mut self, id: EffectId, now: Effect) {
        let one = self.list.iter_mut().find(|(its, _)| *its == id);
        if let Some((_, effect)) = one {
            *effect = now;
        }
    }

    /// Whether another spell, or nothing, comes after it in the list. Only then does anybody read of
    /// its end.
    pub(crate) fn is_last_of_its_spell(&self, id: EffectId) -> bool {
        let mut list = self.iter().skip_while(|(its, _)| *its != id);
        let of = list.next().map(|(_, effect)| effect.of);
        of.is_some() && list.next().map(|(_, effect)| effect.of) != of
    }

    /// Slaps wake somebody who is paralysed: each takes an hour or a round from what paralyses
    /// them. `stun_opponent` in skills.c.
    pub fn slap(&mut self) {
        for (_, effect) in &mut self.list {
            if AffectFlags(effect.change.flags as u64).has(AffectFlags::PARALYSIS) {
                effect.left = effect.left.wrapping_sub(1);
            }
        }
    }
}

/// An effect in a save. Who cast it and what it added to a saving throw is not there, nor that it
/// counted rounds: a stun comes back with as many hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub of: i16,
    pub left: i16,
    pub change: Change,
}

/// The flags of those `own` ones and of all that changes them.
fn given(own: Flags, changes: impl IntoIterator<Item = Change>) -> Flags {
    let flags = changes.into_iter().map(Change::flags);
    flags.fold(own, Flags::with)
}
