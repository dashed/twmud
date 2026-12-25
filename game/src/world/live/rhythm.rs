//! What a skill does to the turns of a fighter: more blows in the next one, or some pulses without
//! anything but blows. Both are for a few at a time, and are over soon, so only those few are here.

use super::{CharacterId, World};

#[derive(Clone, Debug, Default)]
pub(super) struct Rhythms {
    /// So many blows more they have in their next turn, and never 0.
    more_blows: Vec<(CharacterId, i16)>,
    /// So many pulses these monsters only strike, and never 0.
    held_back: Vec<(CharacterId, u32)>,
}

impl Rhythms {
    pub(super) fn forget(&mut self, gone: CharacterId) {
        self.more_blows.retain(|(who, _)| *who != gone);
        self.held_back.retain(|(who, _)| *who != gone);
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

    /// A monster does nothing but strike for so many pulses, whatever it had to wait before:
    /// `mob_wait_state`. False for players, in the shape of a monster too: they get no command
    /// instead.
    pub fn holds_back(&mut self, who: CharacterId, pulses: u32) -> bool {
        let is_monster = self.character(who).is_some_and(|is| !is.is_player());
        if is_monster {
            let held_back = &mut self.fights.rhythms.held_back;
            held_back.retain(|(one, _)| *one != who);
            if pulses > 0 {
                held_back.push((who, pulses));
            }
        }
        is_monster
    }

    /// Whether a monster only strikes for now: `fight_delay`.
    pub fn is_held_back(&self, who: CharacterId) -> bool {
        let mut held_back = self.fights.rhythms.held_back.iter();
        held_back.any(|(one, _)| *one == who)
    }

    /// A pulse has gone by: [`Phase::MonstersRecover`](crate::pulse::Phase::MonstersRecover).
    pub fn monsters_recover(&mut self) {
        self.fights.rhythms.held_back.retain_mut(|(_, pulses)| {
            *pulses -= 1;
            *pulses > 0
        });
    }
}
