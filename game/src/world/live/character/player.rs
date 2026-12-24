//! What only a player has: all that a save holds of them besides what every
//! [`Character`](super::Character) has, and besides their [`Login`](super::Login).

use rules::abilities::Limit;

use super::super::{CharacterId, World};
use super::Who;
use crate::channels::Blocked;
use crate::class::Class;
use crate::effects::numbers::Numbers;
use crate::save::record::{Death, God, GuildPapers, Kills, Poofs, Tongues, Youth};
use crate::save::{Aliases, LongText, Private, ShortText, Skills};
use crate::world::flags::PlayerFlags;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub title: LongText,
    pub account: Account,
    pub learned: Learned,
    pub home: Home,
    pub hands: Hands,
    pub settings: Settings,
    pub guild: GuildRank,
    pub youth: Youth,
    /// Of other players, and by them.
    pub kills: Kills,
    pub rank: Rank,
}

/// How somebody comes into the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    /// Where they play from.
    pub host: Private,
    /// In seconds, up to [`logon`](Account::logon).
    pub played: i32,
    /// Since when they play now, or when they were saved for the last time, in seconds since 1970.
    pub logon: i64,
    /// How often their line dropped.
    pub dropped: i32,
    /// Whether the character may be deleted.
    pub deletion: i16,
}

/// What they are and know. Effects and worn items can add to a skill, which is not in here: see
/// [`skill`](crate::effects::numbers::skill).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Learned {
    /// A bit for each class.
    pub classes: u16,
    /// The highest level that they ever had in each. What they have now is in
    /// [`Life`](super::Life).
    pub highest: [u8; 16],
    /// What a save has as levels of the five classes that there are not.
    pub of_no_class: [u8; 16 - Class::ALL.len()],
    pub skills: Skills,
    /// How often they can still practice.
    pub practices: i8,
    pub tongues: Tongues,
    /// The rule by which hit points grow: 1 or 2.
    pub hit_point_rule: i32,
    pub hero: i32,
    /// The last death, which can be undone.
    pub death: Option<Death>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Home {
    /// The number of the town that they come from.
    pub town: i32,
    /// What the inn asked for the last time.
    pub rent: i32,
}

/// What is added to the dice of the bare hands and to their sides, for good. It counts whenever
/// somebody asks for their [`Numbers`], so whoever trains them has only this to change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    pub dice: i32,
    pub sides: i32,
}

impl Hands {
    /// The numbers of somebody whose hands are trained like this. The sums are bytes in the server.
    pub(super) fn trained(self, own: Numbers) -> Numbers {
        Numbers {
            dice: own.dice.wrapping_add(self.dice as i8),
            sides: own.sides.wrapping_add(self.sides as i8),
            ..own
        }
    }
}

/// What players choose for themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub flags: PlayerFlags,
    pub prompt: ShortText,
    /// The channels to which they do not listen.
    pub channels: Blocked,
    /// The hit points at which they flee.
    pub wimpy: i16,
    pub aliases: Aliases,
}

/// What they are in their guild, which itself is one of their
/// [`Numbers`](crate::effects::numbers::Numbers).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuildRank {
    pub level: i8,
    pub papers: GuildPapers,
}

/// What only gods have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rank {
    /// 0 for a mortal.
    pub trust: i8,
    /// The level from which others see them.
    pub invisible: i8,
    pub god: God,
    /// The kinds of messages that they read.
    pub log: i64,
    pub poofs: Poofs,
}

impl World {
    /// The server does two things with somebody whom it saves. The time that they have played is
    /// counted from `now` on, in seconds since 1970. And a flag that something of theirs gives,
    /// and that was taken away, is back. False if they are gone, or no player.
    pub(crate) fn was_saved(&mut self, who: CharacterId, now: i64) -> bool {
        let own = self.who_is(who);
        let has = self.has_theirs(own);
        let Some(character) = self.characters.get_mut(own) else {
            return false;
        };
        let Who::Player(_, player) = &mut character.who else {
            return false;
        };
        let account = &mut player.account;
        account.played = account.played.wrapping_add((now - account.logon) as i32);
        account.logon = now;
        if let Some(mut effects) = self.effects_mut(has) {
            effects.saved();
        }
        true
    }
}

impl Player {
    pub fn is_god(&self) -> bool {
        self.rank.trust != 0
    }

    /// What the abilities of this player are cut to, if they are of this race.
    pub fn limit(&self, race: i16) -> Limit {
        match self.is_god() {
            true => Limit::GodOrMonster,
            false => Limit::Mortal { race },
        }
    }
}
