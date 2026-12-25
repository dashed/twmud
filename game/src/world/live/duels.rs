//! Who may attack whom: `can_pkill` in act.offensive.c. The rules are about players. Anybody may attack
//! a monster, and a monster of its own attacks whom it wants.
//!
//! What gods have set for the whole game is here as well, and nobody can read it but through the one
//! question, [`World::may_attack`]. A refusal is no `bool`, so nobody takes it for a yes, and it says
//! why:
//!
//! ```
//! use game::world::live::{CannotAttack, CharacterId, World};
//!
//! fn hit(world: &World, who: CharacterId, whom: CharacterId) -> &'static str {
//!     match world.may_attack(who, whom) {
//!         Ok(()) => "You hit them.",
//!         Err(CannotAttack::Gone) => "They aren't here.",
//!         Err(_) => "I'm sorry...you can not hit that player.",
//!     }
//! }
//! ```
//!
//! ```compile_fail,E0308
//! use game::world::live::{CharacterId, World};
//! fn hit(world: &World, who: CharacterId, whom: CharacterId) -> bool {
//!     world.may_attack(who, whom)
//! }
//! ```

use std::collections::BTreeSet;

use crate::world::flags::{PlayerFlags, RoomFlags};

use super::{Character, CharacterId, Player, World};

#[cfg(kani)]
mod proofs;

/// `CAN_PKILL` in [`Kills::flags`](crate::save::record::Kills).
const HAS_AGREED: i32 = 1;

/// Nobody below this level attacks a player, or is attacked by one.
const GROWN_UP: u8 = 5;

/// Which players may attack each other outside of an arena: `PKILLABLE`, which `set pkill` and `pkill`
/// of a god change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Duels {
    Off,
    /// Those of two guilds, if both have agreed to it for good.
    #[default]
    Guilds,
    /// All, but for those of one team.
    Everybody,
}

impl Duels {
    /// `set pkill` takes any number. It says that all is off for most of them, and then the rules are
    /// those of guilds.
    pub fn from_number(number: i32) -> Duels {
        match number {
            0 => Duels::Off,
            2 => Duels::Everybody,
            _ => Duels::Guilds,
        }
    }
}

/// What the gods have set for the whole game. Only their commands change it.
#[derive(Clone, Debug, Default)]
pub(super) struct Decrees {
    /// `PKILLABLE`
    duels: Duels,
    /// The numbers of the guilds that there are: `GUILD_ACTIVE` in `guilds`.
    guilds: BTreeSet<i32>,
}

/// Why nobody comes to harm here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotAttack {
    /// One of the two is not there any more.
    Gone,
    /// They capture flags for the same team.
    SameTeam,
    /// No players fight outside of an arena.
    Off,
    /// One of the two is below the fifth level.
    TooYoung,
    /// The attacker has killed somebody against the rules.
    Killer,
    TooFarApart,
    /// One of the two is in no guild.
    NoGuild,
    SameGuild,
    /// One of the two has not said that others may attack them.
    NotAgreed,
}

/// What the rules ask of each of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Duellist {
    level: u8,
    guild: Option<i32>,
    has_agreed: bool,
    is_killer: bool,
}

/// Whether the first may attack the second outside of an arena.
fn between(duels: Duels, one: Duellist, other: Duellist) -> Result<(), CannotAttack> {
    if duels == Duels::Off {
        return Err(CannotAttack::Off);
    }
    if one.level.min(other.level) < GROWN_UP {
        return Err(CannotAttack::TooYoung);
    }
    if one.is_killer {
        return Err(CannotAttack::Killer);
    }
    let most_apart = match duels {
        Duels::Everybody => 100,
        Duels::Off | Duels::Guilds => 10,
    };
    if one.level.abs_diff(other.level) > most_apart {
        return Err(CannotAttack::TooFarApart);
    }
    if duels == Duels::Everybody {
        return Ok(());
    }
    let (Some(guild), Some(others)) = (one.guild, other.guild) else {
        return Err(CannotAttack::NoGuild);
    };
    if guild == others {
        return Err(CannotAttack::SameGuild);
    }
    match one.has_agreed && other.has_agreed {
        true => Ok(()),
        false => Err(CannotAttack::NotAgreed),
    }
}

impl World {
    /// A god says which players may attack each other from now on.
    pub fn allow_duels(&mut self, duels: Duels) {
        self.decrees.duels = duels;
    }

    /// There is a guild with this number from now on.
    pub fn found_guild(&mut self, number: i32) {
        self.decrees.guilds.insert(number);
    }

    /// There is no guild with this number any more, and whoever was in it is in none.
    pub fn close_guild(&mut self, number: i32) {
        self.decrees.guilds.remove(&number);
    }

    /// Whether the first may attack the second, where they are now: `can_pkill`.
    ///
    /// A player is asked about as themselves, whatever shape they have. So a god who has taken a shape
    /// keeps to the rules while they have it.
    pub fn may_attack(&self, who: CharacterId, whom: CharacterId) -> Result<(), CannotAttack> {
        let body = self.character(who).ok_or(CannotAttack::Gone)?;
        let victim = self.character(self.whose(whom)).ok_or(CannotAttack::Gone)?;
        if body.player().is_some_and(Player::is_god) || !victim.is_player() {
            return Ok(());
        }
        let (one, other) = (self.whose(who), self.whose(whom));
        let team = |who| self.team_of(who).filter(|team| *team > 0);
        if self.decrees.duels == Duels::Everybody && team(one).is_some() && team(one) == team(other)
        {
            return Err(CannotAttack::SameTeam);
        }
        let asked = match body.is_player() {
            true => one,
            false => match self.owner(one) {
                Some(owner) => owner,
                None => return Ok(()),
            },
        };
        let room = self.room_of(who).and_then(|room| self.room(room));
        if room.is_some_and(|room| room.flags.has(RoomFlags::ARENA)) {
            return Ok(());
        }
        let duellist = |who| self.duellist(who).ok_or(CannotAttack::Gone);
        between(self.decrees.duels, duellist(asked)?, duellist(other)?)
    }

    /// The player who is asked about in the place of a monster that attacks. That a pet keeps to the
    /// rules of whom it follows, and as the body that this one has now, is decided here alone.
    fn owner(&self, pet: CharacterId) -> Option<CharacterId> {
        self.leader(pet)
            .filter(|who| self.character(*who).is_some_and(Character::is_player))
    }

    /// The number that programs have given this body for the team for which it captures flags, whatever
    /// it is: which numbers count is up to the rule that asks.
    // TODO(#21): the variable "ctf_team". Until the world has such variables, those of one team may
    // attack each other.
    pub(crate) fn team_of(&self, _body: CharacterId) -> Option<i32> {
        None
    }

    fn duellist(&self, who: CharacterId) -> Option<Duellist> {
        let is = self.character(who)?;
        // It stays with the own body.
        let guild = self.character(self.whose(who))?.causes().own().guild;
        Some(Duellist {
            level: is.life().level(),
            guild: self.decrees.guilds.contains(&guild).then_some(guild),
            // The server keeps it with the own body alone, and asks the shape that leads a monster.
            has_agreed: is
                .player()
                .is_some_and(|is| is.kills.flags & HAS_AGREED != 0),
            is_killer: self.has_chosen(who, PlayerFlags::PKILLER),
        })
    }
}
