//! What a skill does to the turns of whoever uses it, or of the other one: more blows in the next one,
//! or some pulses without anything but blows. Both are for a few at a time, and are over soon, so only
//! those few are here.

use super::{Character, CharacterId, World};

#[derive(Clone, Debug, Default)]
pub(super) struct Rhythms {
    /// So many blows more they have in their next turn, and never 0.
    more_blows: Vec<(CharacterId, i16)>,
    /// So many pulses these monsters only strike, and never 0.
    held_back: Vec<(CharacterId, u32)>,
    /// So many pulses these players, by their own bodies, get no command. It is for their connection to
    /// count them.
    delays: Vec<(CharacterId, u32)>,
}

impl Rhythms {
    pub(super) fn forget(&mut self, gone: CharacterId) {
        self.more_blows.retain(|(who, _)| *who != gone);
        self.held_back.retain(|(who, _)| *who != gone);
        self.delays.retain(|(who, _)| *who != gone);
    }
}

impl World {
    /// Somebody strikes that much more often in their next turn: `bonus_attks`.
    pub fn gains_blows(&mut self, who: CharacterId, more: i16) {
        let all = self.takes_blows(who).saturating_add(more);
        if all != 0 && self.character(who).is_some() {
            self.fights.rhythms.more_blows.push((who, all));
        }
    }

    /// So many blows more somebody has in their next turn.
    pub fn more_blows(&self, who: CharacterId) -> i16 {
        let mut more = self.fights.rhythms.more_blows.iter();
        more.find(|(one, _)| *one == who)
            .map_or(0, |(_, more)| *more)
    }

    /// What somebody has got for their next turn, which they have no more after it.
    pub fn takes_blows(&mut self, who: CharacterId) -> i16 {
        let more = &mut self.fights.rhythms.more_blows;
        let place = more.iter().position(|(one, _)| *one == who);
        place.map_or(0, |place| more.swap_remove(place).1)
    }

    /// Somebody does nothing for so many pulses, whatever they had to wait before: `WAIT_STATE`. A
    /// monster still strikes, and a player gets no command. For a player under a charm it is the one
    /// who has charmed them who waits. Nobody does if whoever [answers](World::answers_for) for them is
    /// a god.
    pub fn holds_back(&mut self, who: CharacterId, pulses: u32) {
        let answers = self.answers_for(who);
        let is_monster = |who| self.character(who).is_some_and(|is| !is.is_player());
        if self.character(answers).is_none_or(Character::is_immortal) {
            return;
        }
        if is_monster(who) {
            let held_back = &mut self.fights.rhythms.held_back;
            held_back.retain(|(one, _)| *one != who);
            if pulses > 0 {
                held_back.push((who, pulses));
            }
        } else if let Some(player) = self.player_in(answers) {
            let delays = &mut self.fights.rhythms.delays;
            delays.retain(|(one, _)| *one != player);
            delays.push((player, pulses));
        }
    }

    /// For how many pulses a monster only strikes: `fight_delay`. Always 0 for a player.
    pub fn held_back(&self, who: CharacterId) -> u32 {
        let mut held_back = self.fights.rhythms.held_back.iter();
        let held_back = held_back.find(|(one, _)| *one == who);
        held_back.map_or(0, |(_, pulses)| *pulses)
    }

    /// Which players get no command, and for how many pulses, since this was asked last: each by the body
    /// in which they act now. The loop of the game asks before the next command and tells their
    /// connections: [`Client::wait`](crate::client::Client::wait). Whoever has none waits for nothing.
    pub fn takes_delays(&mut self) -> Vec<(CharacterId, u32)> {
        let mut delays = std::mem::take(&mut self.fights.rhythms.delays);
        for (who, _) in &mut delays {
            *who = self.body_of(*who);
        }
        delays
    }

    /// A pulse has gone by: [`Phase::MonstersRecover`](crate::pulse::Phase::MonstersRecover).
    pub fn monsters_recover(&mut self) {
        self.fights.rhythms.held_back.retain_mut(|(_, pulses)| {
            *pulses -= 1;
            *pulses > 0
        });
    }
}
