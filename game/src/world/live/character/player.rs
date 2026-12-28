//! What only a player has: all that a save holds of them besides what every
//! [`Character`](super::Character) has, and besides their [`Login`](super::Login).

use rules::abilities::Limit;

use super::super::{CharacterId, Place, World};
use super::{Aliases, Who};
use crate::calendar::UnixTime;
use crate::channels::Blocked;
use crate::channels::entry::Wanted;
use crate::class::Class;
use crate::effects::numbers::Numbers;
use crate::save::record::{Death, God, GuildPapers, Kills, Poofs, Tongues, Youth};
use crate::save::{LongText, Private, ShortText, Skills};
use crate::world::flags::PlayerFlags;

/// `HOUSED` in structs.h: they have rented for longer, and pay nothing for the time.
pub(crate) const HOUSED: i16 = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    /// Absent while a fresh edit has yet to put words behind their name.
    pub title: Option<LongText>,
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

impl Account {
    pub(crate) fn played_through(&self, now: i64) -> i32 {
        self.played.wrapping_add((now - self.logon) as i32)
    }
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
    /// The number of the room, or 0 for somebody who has no home of their own.
    pub(super) town: i32,
    /// What the inn asked for the last time.
    pub rent: i32,
}

impl Home {
    pub fn new(town: i32, rent: i32) -> Home {
        Home { town, rent }
    }

    /// The number as their save has it. Whoever wants to go there asks [`World::home_of`], which says
    /// who has none.
    pub fn as_saved(&self) -> i32 {
        self.town
    }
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

    /// They reach a level that they never had. A monk hits more often with one, and harder with
    /// another, and whoever learns anything else forgets all of that.
    pub(super) fn train(&mut self, class: Class, level: u8) {
        *self = match (class, level % 10) {
            (Class::Monk, 5) => Hands {
                dice: self.dice.wrapping_add(1),
                ..*self
            },
            (Class::Monk, 0) => Hands {
                sides: self.sides.wrapping_add(1),
                ..*self
            },
            (Class::Monk, _) => *self,
            _ => Hands::default(),
        };
    }
}

/// What players choose for themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub flags: PlayerFlags,
    pub prompt: ShortText,
    /// The channels to which they do not listen.
    pub channels: Blocked,
    /// The hit points at which they flee in their own body.
    pub wimpy: i16,
    pub aliases: Aliases,
}

/// Their guild and what they are in it. [`World::guild_of`] says in which they are now.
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
    /// Of what they read in the log.
    pub log: Wanted,
    pub poofs: Poofs,
}

impl World {
    /// What the player has chosen whose body this is, to change it.
    pub fn settings_mut(&mut self, body: CharacterId) -> Option<&mut Settings> {
        Some(&mut self.player_mut(body)?.settings)
    }

    /// The inn asks for so much each day from now on: `rent_cost`.
    pub fn is_asked_for(&mut self, body: CharacterId, rent: i32) {
        if let Some(player) = self.player_mut(body) {
            player.home.rent = rent;
        }
    }

    /// They play from here now. `update_hostname` remembers the player
    /// on the line even when they are in a borrowed monster.
    pub fn plays_from(&mut self, body: CharacterId, host: &[u8]) -> Option<Private> {
        let own = self.who_is(body);
        let player = self.player_mut(own)?;
        let here = Private(ShortText::cut(host).0);
        Some(std::mem::replace(&mut player.account.host, here))
    }

    /// They have left the inn, which kept what is theirs: the flag `HOUSED`.
    pub fn has_checked_out(&mut self, body: CharacterId) {
        if let Some(player) = self.player_mut(body) {
            player.account.deletion &= !HOUSED;
        }
    }

    /// What only a player has, whatever body they are in: [`World::player_of`].
    pub(in crate::world::live) fn player_mut(&mut self, body: CharacterId) -> Option<&mut Player> {
        let own = self.whose(body);
        match &mut self.characters.get_mut(own)?.who {
            Who::Player(_, player) => Some(player),
            Who::Monster(_) | Who::Shape(_) => None,
        }
    }

    /// What stands behind the name of a player: nothing for a monster, nor for the shape of a player.
    pub fn title_of(&self, who: CharacterId) -> &[u8] {
        let player = self.character(who).and_then(|is| is.player());
        player.map(Player::title).unwrap_or_default()
    }

    /// This stands behind their name from now on. False for a monster and for the shape of a player.
    pub(crate) fn chooses_title(&mut self, who: CharacterId, title: Option<LongText>) -> bool {
        let is = self.characters.get_mut(who).map(|is| &mut is.who);
        let Some(Who::Player(_, player)) = is else {
            return false;
        };
        player.title = title;
        true
    }

    /// Time played counts from `now` on, in seconds since 1970. A lost
    /// flag given by equipment is back. Saving a shape temporarily gives
    /// the player their things and copies the shape's state to the waiting
    /// body, resetting its timer. None if they are gone, or no player.
    pub(crate) fn was_saved<T>(
        &mut self,
        who: CharacterId,
        now: i64,
        record: impl FnOnce(&Self) -> T,
    ) -> Option<T> {
        let own = self.who_is(who);
        let has = self.has_theirs(own);
        let character = self.characters.get_mut(own)?;
        let Who::Player(_, player) = &mut character.who else {
            return None;
        };
        let account = &mut player.account;
        account.played = account.played_through(now);
        account.logon = now;
        if has != own {
            self.home_goes_along(has, own);
            let points = self.hit_points_in(has, own, UnixTime(now));
            self.life_goes_along(has, own, Some(points));
            self.traits_go_along(has, own);
            self.records_coins(has);
            self.clear_idle(own);
        }
        if let Some(mut effects) = self.effects_mut(has) {
            effects.saved();
        }
        let recorded = record(self);
        if has != own && !self.belongings(own).is_empty() {
            // SaveChar hands the pack over and back, even on a failed write.
            // Gear the shape was wearing ends up in the same slots. Leave it
            // there throughout. Anything the waiting body had comes back too.
            let pack: Vec<_> = self.items_in(Place::Carried(has)).collect();
            for item in pack {
                let sent = self.put(item, Place::Carried(own));
                debug_assert!(sent.is_ok());
            }
            let back = self.hand_over(&[own], Place::Carried(has));
            debug_assert!(back.is_ok());
        }
        Some(recorded)
    }
}

impl Player {
    /// What an editor, script or save reads even while a title is unwritten.
    pub fn title(&self) -> &[u8] {
        self.title
            .as_ref()
            .map(LongText::as_bytes)
            .unwrap_or_default()
    }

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
