//! What is set for a body, by whoever acts in it or by the game: `specials.flags`, `channels` and
//! `invis_level` of the C++ server.
//!
//! What a player has set is theirs, and goes along into a shape. A monster has its own, also while a
//! god has borrowed it.

use super::super::{CharacterId, World};
use super::Who;
use crate::channels::Blocked;
use crate::channels::entry::Wanted;
use crate::save::record::Poofs;
use crate::world::flags::PlayerFlags;

/// What a monster has of it. No file says anything of this, and no save keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Chosen {
    flags: PlayerFlags,
    blocked: Blocked,
    wanted: Wanted,
    unseen_below: i8,
    weak_at: i16,
    pub(super) poofs: Poofs,
}

impl Default for Chosen {
    /// A monster comes with this: whoever makes it say something reads that they did.
    fn default() -> Chosen {
        Chosen {
            flags: PlayerFlags::ECHO,
            blocked: Blocked::default(),
            wanted: Wanted::default(),
            unseen_below: 0,
            weak_at: 0,
            poofs: Poofs::default(),
        }
    }
}

impl World {
    /// All that is set for whoever acts in this body. It goes along into another shape. A god who has
    /// borrowed a monster has what is set for that.
    pub fn chosen(&self, body: CharacterId) -> PlayerFlags {
        let is = self.character(self.whose(body)).map(|is| &is.who);
        is.map_or(PlayerFlags::default(), |who| match who {
            Who::Player(_, player) => player.settings.flags,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.flags,
        })
    }

    pub fn has_chosen(&self, body: CharacterId, flag: PlayerFlags) -> bool {
        self.chosen(body).has(flag)
    }

    /// This is set for them from now on, or not any more. False if they are gone.
    pub fn choose(&mut self, body: CharacterId, flag: PlayerFlags, on: bool) -> bool {
        let own = self.whose(body);
        let Some(is) = self.characters.get_mut(own) else {
            return false;
        };
        let flags = match &mut is.who {
            Who::Player(_, player) => &mut player.settings.flags,
            Who::Monster(monster) | Who::Shape(monster) => &mut monster.chosen.flags,
        };
        *flags = match on {
            true => flags.with(flag),
            false => flags.without(flag),
        };
        true
    }

    /// `PLR_COLOR`
    pub fn sees_colors(&self, who: CharacterId) -> bool {
        self.has_chosen(who, PlayerFlags::COLOR)
    }

    /// The channels to which nobody listens in this body. A player who takes a shape listens to all
    /// of them there, and has blocked what they had blocked when they are back.
    pub fn blocked(&self, body: CharacterId) -> Blocked {
        let who = self.character(body).map(|is| &is.who);
        who.map_or(Blocked::default(), |who| match who {
            Who::Player(_, player) => player.settings.channels,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.blocked,
        })
    }

    /// These are the channels to which nobody listens in this body from now on. False if it is gone.
    pub fn block(&mut self, body: CharacterId, blocked: Blocked) -> bool {
        let Some(is) = self.characters.get_mut(body) else {
            return false;
        };
        match &mut is.who {
            Who::Player(_, player) => player.settings.channels = blocked,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.blocked = blocked,
        }
        true
    }

    /// Of what whoever is in this body wants to read in the log: `log_flags`. As with the channels, a player
    /// who takes a shape has not chosen anything there.
    pub fn wants_of_the_log(&self, body: CharacterId) -> Wanted {
        let who = self.character(body).map(|is| &is.who);
        who.map_or(Wanted::default(), |who| match who {
            Who::Player(_, player) => player.rank.log,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.wanted,
        })
    }

    /// Whoever is in this body wants to read of this from now on. Nothing happens if it is gone.
    pub fn wants_to_read(&mut self, body: CharacterId, wanted: Wanted) {
        let who = self.characters.get_mut(body).map(|is| &mut is.who);
        match who {
            Some(Who::Player(_, player)) => player.rank.log = wanted,
            Some(Who::Monster(monster) | Who::Shape(monster)) => monster.chosen.wanted = wanted,
            None => {}
        }
    }

    /// With so many hit points or fewer whoever is in this body is weak: `GET_WIMPY`. With 0 the game says when.
    /// As with the channels, a player who takes a shape has not chosen anything there.
    pub(crate) fn weak_at(&self, body: CharacterId) -> i16 {
        let who = self.character(body).map(|is| &is.who);
        who.map_or(0, |who| match who {
            Who::Player(_, player) => player.settings.wimpy,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.weak_at,
        })
    }

    /// When they have chosen to flee. A god in a borrowed monster has that monster's choice.
    pub(crate) fn flees_at(&self, body: CharacterId) -> Option<i16> {
        self.has_chosen(body, PlayerFlags::WIMPY)
            .then(|| self.weak_at(body))
    }

    /// The choice goes along into a shape. The number belongs to this body alone.
    pub(crate) fn set_wimpy(&mut self, body: CharacterId, typed: Option<i32>) -> bool {
        let at = when_to_flee(self.has_chosen(body, PlayerFlags::WIMPY), typed);
        if !self.choose(body, PlayerFlags::WIMPY, at.is_some()) {
            return false;
        }
        let who = self.characters.get_mut(body).map(|is| &mut is.who);
        let own = match who {
            Some(Who::Player(_, player)) => &mut player.settings.wimpy,
            Some(Who::Monster(monster) | Who::Shape(monster)) => &mut monster.chosen.weak_at,
            None => return false,
        };
        *own = at.unwrap_or(0);
        true
    }

    /// Only a trust from here on sees this body: `invis_level`. A god sets it for the one in which
    /// they are, and the game for one whose player has lost their link. Nobody takes it along into
    /// another body.
    pub fn unseen_below(&self, body: CharacterId) -> i8 {
        let who = self.character(body).map(|is| &is.who);
        who.map_or(0, |who| match who {
            Who::Player(_, player) => player.rank.invisible,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.unseen_below,
        })
    }

    /// Only this trust and more sees this body from now on. False if it is gone.
    pub fn hides_below(&mut self, body: CharacterId, trust: i8) -> bool {
        let Some(is) = self.characters.get_mut(body) else {
            return false;
        };
        match &mut is.who {
            Who::Player(_, player) => player.rank.invisible = trust,
            Who::Monster(monster) | Who::Shape(monster) => monster.chosen.unseen_below = trust,
        }
        true
    }
}

/// A number sets the threshold. A negative one or no argument toggles the choice.
fn when_to_flee(on: bool, typed: Option<i32>) -> Option<i16> {
    match typed {
        Some(at) if at >= 0 => Some(i16::try_from(at).unwrap_or(i16::MAX)),
        _ if on => None,
        _ => Some(0),
    }
}

#[cfg(kani)]
mod proofs {
    use super::when_to_flee;

    fn check(change: impl FnOnce(bool, Option<i32>) -> Option<i16>) {
        let on = kani::any();
        let typed: Option<i32> = kani::any();
        let number = typed.unwrap_or(-1);
        let limit = i32::from(i16::MAX);
        kani::cover!(on && typed.is_none(), "they turn it off");
        kani::cover!(!on && number < -1, "a negative number turns it on");
        kani::cover!(on && number == 0, "the game chooses for them");
        kani::cover!(number > limit, "they ask for more than fits");
        let at = change(on, typed);
        assert_eq!(at.is_some(), number >= 0 || !on);
        assert_eq!(i32::from(at.unwrap_or(0)), number.clamp(0, limit));
    }

    #[kani::proof]
    fn only_a_number_sets_the_threshold() {
        check(when_to_flee);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_threshold_that_wraps_is_noticed() {
        check(|on, typed| when_to_flee(on, typed.map(|n| i32::from(n as i16))));
    }
}
