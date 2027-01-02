//! What a character is under, and what is seen of that.
//!
//! Nothing here keeps what a character is like in the end. A flag is there because something gives
//! it: the race or the record of the monster, a worn item, an effect, or a skill or program that
//! set it by hand; and because nothing has taken it away since, as an attack does with
//! invisibility. A number is the character's own and what all of these add. So when one giver goes,
//! the others are still there, and to end something twice changes nothing.
//!
//! The rules have the names that `spec/flags.spock` and `spec/effects.spock` give them:
//!
//! - `the_flag_has_a_cause`: [`Effects::flags`] has a flag if and only if something gives it and
//!   nothing holds it down.
//! - `whoever_goes_takes_only_their_own`: after [`Effects::end`], a flag that something else gives
//!   is still seen if it was seen before, and none is seen that was not. Of the numbers, exactly
//!   what the effect changed is gone.
//! - `what_has_ended_does_nothing`: to end or to count down an effect that is not there any more
//!   changes nothing.
//! - `each_effect_counts_once`: no two in the list have the same id, and [`Effects::of_save`] has
//!   each effect of the save once.
//!
//! Besides, no order matters: neither [`Flags::with_all`] nor
//! [`Numbers::changed`](numbers::Numbers::changed) depend on the order of the changes. The one
//! place where it does is written there.

pub mod change;
pub mod lasting;
pub mod numbers;

#[cfg(kani)]
mod proofs;

use alloc::vec::Vec;

use crate::flags::AffectFlags;
use change::{Change, Flags};
use lasting::{Caster, Effect, Joining, Kept, Lasts, Passed};

/// One effect of one character, for its timer. No other effect of that character ever gets the
/// same, so a timer that comes too late finds nothing. Whoever logs in is another character, with
/// ids of their own: a timer needs to know the character, too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectId(u64);

/// In seconds.
const LONGEST_ABSENCE: i64 = 24 * 60 * 60;

/// What gives a character flags besides effects.
#[derive(Clone, Copy)]
pub struct Besides<'a> {
    /// The race of a player, or the record of a monster.
    pub own: Flags,
    /// All that worn items change.
    pub worn: &'a [Change],
}

/// What a character is under, besides what they are and wear.
///
/// The flags follow from this, and there is nothing else that could be written instead:
///
/// ```compile_fail,E0616
/// use rules::effects::{Effects, change::Flags};
/// fn vanish(effects: &mut Effects<u8>, flags: Flags) {
///     effects.by_hand = flags;
/// }
/// ```
/// ```compile_fail,E0616
/// use rules::effects::Effects;
/// fn forget(effects: &mut Effects<u8>) {
///     effects.list.clear();
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Effects<W: Copy> {
    /// The newest first, as the server lists them.
    list: Vec<(EffectId, Effect<W>)>,
    /// How many there ever were.
    came: u64,
    /// Set by a skill, a spell or a program, until something takes them away.
    by_hand: Flags,
    /// Taken away although something may still give them, until something gives them anew.
    held_down: Flags,
}

/// One reading of the effects of a single body, newest first. The list
/// cannot change underneath it and no state carries over to another reading.
pub struct Listing<'a, W: Copy> {
    effects: &'a Effects<W>,
    next: usize,
    previous: i16,
}

impl<W: Copy> Listing<'_, W> {
    /// What to name next. A single spell can change several things in a
    /// row. Keep its first entry, and any later one after a different spell.
    pub fn take(&mut self) -> Option<i16> {
        while self.next < self.effects.list.len() {
            let of = self.effects.list[self.next].1.of;
            self.next += 1;
            if of != self.previous {
                self.previous = of;
                return Some(of);
            }
        }
        None
    }
}

/// An effect whose hour or round is over.
#[derive(Clone, Copy, Debug)]
pub struct Over<W: Copy> {
    /// As it is now, or was in the end.
    pub effect: Effect<W>,
    /// The mana that it cost who cast it.
    pub paid: i32,
    /// It is gone.
    pub ends: bool,
    /// Another spell, or nothing, came after it in the list. Only then does anybody read of its
    /// end.
    pub is_last_of_its_spell: bool,
}

impl<W: Copy> Effects<W> {
    pub const fn new() -> Effects<W> {
        Effects {
            list: Vec::new(),
            came: 0,
            by_hand: Flags::NONE,
            held_down: Flags::NONE,
        }
    }

    /// From the newest to the oldest.
    pub fn list(&self) -> &[(EffectId, Effect<W>)] {
        &self.list
    }

    /// As in `show_affect`, zero is the number before the first one.
    pub fn listing(&self) -> Listing<'_, W> {
        Listing {
            effects: self,
            next: 0,
            previous: 0,
        }
    }

    /// Where it is in the list.
    fn place(&self, id: EffectId) -> Option<usize> {
        let mut place = 0;
        while place < self.list.len() && self.list[place].0.0 != id.0 {
            place += 1;
        }
        if place < self.list.len() {
            Some(place)
        } else {
            None
        }
    }

    pub fn get(&self, id: EffectId) -> Option<&Effect<W>> {
        match self.place(id) {
            Some(place) => Some(&self.list[place].1),
            None => None,
        }
    }

    /// Whether a spell or skill has an effect: `affected_by_spell`.
    pub fn any_of(&self, of: i16) -> bool {
        let mut place = 0;
        while place < self.list.len() && self.list[place].1.of != of {
            place += 1;
        }
        place < self.list.len()
    }

    /// All that changes somebody who wears this: what each effect does, from the newest to the
    /// oldest, and then what is worn.
    pub fn changes(&self, worn: &[Change]) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut at = 0;
        while at < self.list.len() {
            changes.push(self.list[at].1.change);
            at += 1;
        }
        changes.extend_from_slice(worn);
        changes
    }

    // ---- Flags ----

    /// The flags that a character has now.
    pub fn flags(&self, besides: Besides) -> Flags {
        let given = besides.own.with_all(&self.changes(besides.worn));
        given.with(self.by_hand).without(self.held_down)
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

    /// Whoever had these flags by birth has others from now on, and nothing holds those down. What an effect or
    /// an item gives stays. The C++ server cannot tell what was set by hand from what is there by birth, so
    /// that goes, too.
    pub fn is_born_with(&mut self, had: Flags, has: Flags) {
        self.by_hand = self.by_hand.without(had);
        self.held_down = self.held_down.without(has);
    }

    /// An item that changes this is put on. What it gives is there again, whatever took it away.
    pub fn put_on(&mut self, changes: &[Change]) {
        let given = Flags::NONE.with_all(changes);
        self.held_down = self.held_down.without(given);
    }

    /// A save takes off all that is worn and every effect, and puts them on again. So what they
    /// give is there again; what only the race gives stays away. `write_player` in db.player.c.
    pub fn saved(&mut self, worn: &[Change]) {
        self.put_on(&self.changes(worn));
    }

    // ---- Effects ----

    /// A new one: `affect_to_char`.
    pub fn begin(&mut self, effect: Effect<W>) -> EffectId {
        let id = EffectId(self.came);
        self.came += 1;
        self.put_on(&[effect.change]);
        self.list.insert(0, (id, effect));
        id
    }

    /// A new one, which is made one with the newest of the same spell that changes the same:
    /// `affect_join`. The hour of what comes out begins now.
    pub fn join(&mut self, effect: Effect<W>, joining: Joining) -> EffectId {
        let mut place = 0;
        while place < self.list.len() && !self.list[place].1.is_like(&effect) {
            place += 1;
        }
        if place < self.list.len() {
            let (_, other) = self.list.remove(place);
            self.begin(effect.joined(&other, joining))
        } else {
            self.begin(effect)
        }
    }

    /// Ends one. False if it is not there: it has ended before.
    pub fn end(&mut self, id: EffectId) -> bool {
        match self.place(id) {
            Some(place) => {
                self.list.remove(place);
                true
            }
            None => false,
        }
    }

    /// Ends all of a spell or skill: `affect_from_char`.
    pub fn end_all_of(&mut self, of: i16) {
        let mut at = 0;
        while at < self.list.len() {
            if self.list[at].1.of == of {
                self.list.remove(at);
            } else {
                at += 1;
            }
        }
    }

    /// The caster lets go of one spell or all their spells. The original effect and its
    /// timer stay in place. Only the first in each run of the same kind can be announced,
    /// even if somebody else cast that one.
    #[must_use]
    pub fn stops_paying(&mut self, caster: W, spell: Option<i16>) -> Vec<i16>
    where
        W: PartialEq,
    {
        let mut told = Vec::new();
        let mut previous = 0;
        let mut at = 0;
        while at < self.list.len() {
            let effect = self.list[at].1;
            let own = match effect.caster {
                Some(who) => who == caster,
                None => false,
            };
            let wanted = match spell {
                Some(of) => of == effect.of,
                None => true,
            };
            if own && wanted && !effect.lasts.is_a_form() {
                self.list[at].1.caster = None;
                if previous != effect.of {
                    told.push(effect.of);
                }
            }
            previous = effect.of;
            at += 1;
        }
        told
    }

    /// Ends all, as a death does.
    pub fn end_all(&mut self) {
        self.list = Vec::new();
    }

    /// They follow nobody's will any more, nor anybody: what `stop_follower` ends.
    pub fn free(&mut self) {
        let mut at = 0;
        while at < self.list.len() {
            if self.list[at].1.charms() {
                self.list.remove(at);
            } else {
                at += 1;
            }
        }
        self.clear(Flags::affected(AffectFlags::CHARM));
        self.leave_group();
    }

    /// Whatever put them into a group, they are in none now.
    pub fn leave_group(&mut self) {
        self.clear(Flags::affected(AffectFlags::GROUP));
    }

    // ---- Saves ----

    /// What a save keeps, in its order: `putaffects` in db.player.c.
    pub fn kept(&self) -> Vec<Kept> {
        let mut all = Vec::new();
        let mut at = 0;
        while at < self.list.len() {
            if let Some(kept) = self.list[at].1.kept() {
                all.push(kept);
            }
            at += 1;
        }
        all
    }

    /// What somebody is under who logs in with this save: `getaffects`. Each is there once, and the
    /// last of the save is the newest now. One whose last hour had begun is over. No flag is set by
    /// hand any more, and none is taken away.
    // semguard: -proved-is-used -- the game calls it by another name of the type, `game::effects::Effects`
    pub fn of_save(kept: &[Kept]) -> Effects<W> {
        let mut back = Effects::new();
        let mut at = 0;
        while at < kept.len() {
            let Kept { of, left, change } = kept[at];
            if left != 0 {
                back.begin(Effect {
                    of,
                    left,
                    change,
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
            at += 1;
        }
        back
    }

    /// Whoever was not in the game for 24 hours, by the clock, is under nothing any more: what
    /// interpreter.c does after a login. `away` is in seconds.
    pub fn was_away(&mut self, away: i64) {
        if away >= LONGEST_ABSENCE {
            self.end_all();
        }
    }

    // ---- Time ----

    /// The hour or the round of one is over, which may end it. None if it is not there: it has
    /// ended before. For `caster` and `saves` see [`Effect::passes`].
    pub fn passes(&mut self, id: EffectId, caster: Option<Caster>, saves: bool) -> Option<Over<W>> {
        match self.place(id) {
            Some(place) => {
                let mut effect = self.list[place].1;
                let Passed { paid, ends } = effect.passes(caster, saves);
                let next = place + 1;
                let is_last_of_its_spell =
                    next == self.list.len() || self.list[next].1.of != effect.of;
                if ends {
                    self.list.remove(place);
                } else {
                    self.list[place].1 = effect;
                }
                Some(Over {
                    effect,
                    paid,
                    ends,
                    is_last_of_its_spell,
                })
            }
            None => None,
        }
    }

    /// Slaps wake somebody who is paralysed: each takes an hour or a round from what paralyses
    /// them. `stun_opponent` in skills.c.
    pub fn slap(&mut self) {
        let mut at = 0;
        while at < self.list.len() {
            let effect = &mut self.list[at].1;
            if AffectFlags(effect.change.flags as u64).has(AffectFlags::PARALYSIS) {
                effect.left = effect.left.wrapping_sub(1);
            }
            at += 1;
        }
    }
}

impl<W: Copy> Default for Effects<W> {
    fn default() -> Effects<W> {
        Effects::new()
    }
}
