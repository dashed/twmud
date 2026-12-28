//! Who may attack whom: `can_pkill` in act.offensive.c. The rules are about players. Anybody may attack
//! a monster, and a monster of its own attacks whom it wants.
//!
//! What gods have set for the whole game is here as well, and whether a player has agreed to duels.
//! Nobody asks for these to decide about a fight: that is the one question, [`World::may_attack`]. A
//! refusal is no `bool`, so nobody takes it for a yes, and it says why:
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

use crate::world::flags::{PlayerFlags, RoomFlags};

use crate::world::variables::{Owner, Value};

use super::{Character, CharacterId, Guild, ItemId, Player, RoomId, World};

#[cfg(kani)]
mod proofs;

/// `CAN_PKILL` in [`Kills::flags`](crate::save::record::Kills).
const HAS_AGREED: i32 = 1;

/// Nobody below this level attacks a player, or is attacked by one.
const GROWN_UP: u8 = 5;

/// Which players may attack each other outside of an arena: `PKILLABLE`, which `set pkill` and `pkill`
/// of a god change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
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

/// Initial settings for the world. Once play begins only the gods can change them.
#[derive(Clone, Debug, Default)]
pub(super) struct Decrees {
    /// `PKILLABLE`
    duels: Duels,
    /// `CHAOS`
    chaos: bool,
    alms: Alms,
    most_granted: MostGranted,
    /// Groups of any levels learn as others do: `GROUP_RES`.
    open_groups: bool,
    /// `AREA_FX_DEADLY`
    deadly_areas: bool,
    /// `PeacefulFlag` is down.
    no_peace: bool,
}

/// No god gives anybody more experience than this at once: `MAX_EXP_REIMB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MostGranted(i32);

impl Default for MostGranted {
    fn default() -> MostGranted {
        MostGranted(100_000)
    }
}

/// What a fountain gives whoever begs there and has learned nothing yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alms {
    /// As much experience as all levels before this one ask for: `FOUNTAIN_LEVEL`.
    pub level: u8,
    /// `FOUNTAIN_GOLD`
    pub gold: u32,
}

impl Default for Alms {
    fn default() -> Alms {
        Alms { level: 3, gold: 0 }
    }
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

/// Whoever is in no guild cannot agree to duels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoGuild;

/// What the rules ask of a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duellist {
    pub level: u8,
    pub guild: Option<Guild>,
    pub has_agreed: bool,
    pub is_killer: bool,
}

/// Who attacks, for the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attacker {
    /// In their own body.
    God,
    /// One that follows no player.
    Monster,
    /// A player, or a monster that follows this one.
    Of(Duellist),
}

/// What `Variable::Value` compares. A character or item must still be there.
/// A room keeps its identity as a team even after the room is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Team {
    Number(i64),
    Character(CharacterId),
    Item(ItemId),
    Room(RoomId),
}

impl Team {
    pub(crate) fn number(n: i64) -> Option<Self> {
        (n != 0).then_some(Self::Number(n))
    }

    fn positive(self) -> bool {
        !matches!(self, Self::Number(n) if n <= 0)
    }
}

/// All that the rules ask of an attack. That the C++ server decides the same for each of them,
/// conformance/equal.sh proves (`equal::duels`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attack {
    pub duels: Duels,
    pub by: Attacker,
    /// `None` is a monster.
    pub on: Option<Duellist>,
    /// The team that programs have given to each of the two, if any. When a number,
    /// only one above 0 counts here.
    pub teams: [Option<Team>; 2],
    pub is_in_arena: bool,
}

impl Attack {
    pub fn is_allowed(&self) -> Result<(), CannotAttack> {
        let (attacker, Some(victim)) = (self.by, self.on) else {
            return Ok(());
        };
        if attacker == Attacker::God {
            return Ok(());
        }
        let [team, others] = self.teams.map(|team| team.filter(|team| team.positive()));
        if self.duels == Duels::Everybody && team.is_some() && team == others {
            return Err(CannotAttack::SameTeam);
        }
        match attacker {
            Attacker::Of(player) if !self.is_in_arena => between(self.duels, player, victim),
            _ => Ok(()),
        }
    }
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

    /// A night of chaos begins with `-x`. A god begins or ends one with `set chaos`.
    pub fn set_chaos(&mut self, is_on: bool) {
        self.decrees.chaos = is_on;
    }

    /// `set fountlev` and `set fountgold`
    pub fn set_alms(&mut self, alms: Alms) {
        self.decrees.alms = alms;
    }

    /// `exp auth`
    pub fn lets_gods_grant(&mut self, most: i32) {
        self.decrees.most_granted = MostGranted(most);
    }

    pub fn most_granted(&self) -> i32 {
        self.decrees.most_granted.0
    }

    /// `set group`. Nothing asks for it but the list of what gods have set.
    pub fn opens_groups(&mut self, are_open: bool) {
        self.decrees.open_groups = are_open;
    }

    pub fn are_groups_open(&self) -> bool {
        self.decrees.open_groups
    }

    /// `set areafx`: whether magic that strikes a whole room strikes every player there, but for whoever goes
    /// with the one who casts it.
    pub fn makes_areas_deadly(&mut self, are_deadly: bool) {
        self.decrees.deadly_areas = are_deadly;
    }

    pub fn are_areas_deadly(&self) -> bool {
        self.decrees.deadly_areas
    }

    /// `set peaceful`: whether there are rooms in which nobody begins a fight.
    pub fn keeps_peace(&mut self, is_kept: bool) {
        self.decrees.no_peace = !is_kept;
    }

    /// Whether nobody may start a fight here: `is_peaceful_around`. A god can lift the ban for all rooms.
    pub fn is_peaceful_around(&self, who: CharacterId) -> bool {
        let room = self.room_of(who).and_then(|room| self.room(room));
        !self.decrees.no_peace && room.is_some_and(|room| room.flags.has(RoomFlags::PEACEFUL))
    }

    pub fn alms(&self) -> Alms {
        self.decrees.alms
    }

    /// Whoever dies comes back with all their strength, and not with one hit point.
    pub fn is_chaos_night(&self) -> bool {
        self.decrees.chaos
    }

    /// Every player may attack every other one. Whoever is killed by another one lives on then, as in an
    /// arena, and keeps what they have.
    pub fn is_free_for_all(&self) -> bool {
        self.decrees.duels == Duels::Everybody
    }

    /// Which players may attack each other, for whoever is told of it. Nobody decides by this whether
    /// somebody may attack somebody: that is [`World::may_attack`].
    pub fn duels(&self) -> Duels {
        self.decrees.duels
    }

    /// A player says that others may attack them, and only a god takes that back. Whoever is in no guild
    /// cannot, and what they had said is forgotten. In another shape they say it for themselves, but
    /// [`World::may_attack`] asks the shape that leads a monster, which has said nothing.
    pub fn agree(&mut self, who: CharacterId) -> Result<(), NoGuild> {
        self.forget_without_guild(who);
        self.guild_of(who).ok_or(NoGuild)?;
        let flags = self.agreement_of(who).ok_or(NoGuild)?;
        *flags |= HAS_AGREED;
        Ok(())
    }

    /// A god takes that back.
    pub fn disagree(&mut self, who: CharacterId) {
        if let Some(flags) = self.agreement_of(who) {
            *flags &= !HAS_AGREED;
        }
    }

    /// Whether a player has said it. It is forgotten if they are in no guild any more.
    pub fn still_agrees(&mut self, who: CharacterId) -> bool {
        self.forget_without_guild(who);
        self.agreement_of(who)
            .is_some_and(|flags| *flags & HAS_AGREED != 0)
    }

    /// The same, for whoever only shows it.
    pub fn has_agreed(&self, who: CharacterId) -> bool {
        let is = self.player_of(who);
        is.is_some_and(|is| is.kills.flags & HAS_AGREED != 0)
    }

    fn forget_without_guild(&mut self, who: CharacterId) {
        if self.guild_of(who).is_none() {
            self.disagree(who);
        }
    }

    /// Where a player has said it, whatever shape they have. No monster has.
    fn agreement_of(&mut self, who: CharacterId) -> Option<&mut i32> {
        Some(&mut self.player_mut(who)?.kills.flags)
    }

    /// Whether the first may attack the second, where they are now: `can_pkill`.
    ///
    /// A player is asked about as themselves, whatever shape they have. So a god who has taken a shape
    /// keeps to the rules while they have it.
    pub fn may_attack(&self, who: CharacterId, whom: CharacterId) -> Result<(), CannotAttack> {
        let (one, other) = (self.whose(who), self.whose(whom));
        let body = self.character(who).ok_or(CannotAttack::Gone)?;
        let victim = self.character(other).ok_or(CannotAttack::Gone)?;
        let duellist = |who| self.duellist(who).ok_or(CannotAttack::Gone);
        let player = match body.is_player() {
            true => Some(one),
            false => self.owner(one),
        };
        let by = match player {
            _ if body.player().is_some_and(Player::is_god) => Attacker::God,
            Some(player) => Attacker::Of(duellist(player)?),
            None => Attacker::Monster,
        };
        let on = match victim.is_player() {
            true => Some(duellist(other)?),
            false => None,
        };
        let room = self.room_of(who).and_then(|room| self.room(room));
        let attack = Attack {
            duels: self.decrees.duels,
            by,
            on,
            teams: [self.team_of(one), self.team_of(other)],
            is_in_arena: room.is_some_and(|room| room.flags.has(RoomFlags::ARENA)),
        };
        attack.is_allowed()
    }

    /// A player has killed another one whom they may not attack. They may attack nobody any more until
    /// they die.
    pub(crate) fn outlaws(&mut self, who: CharacterId) {
        self.choose(who, PlayerFlags::PKILLER, true);
    }

    /// Whoever dies has paid for what they have done to others.
    pub(crate) fn absolves(&mut self, who: CharacterId) {
        let done = PlayerFlags::PKILLER
            .with(PlayerFlags::LOSER)
            .with(PlayerFlags::THIEF);
        self.choose(who, done, false);
    }

    /// What a killing is worth to a player, and one more for whoever has died, if it is murder. A
    /// monster that has killed for somebody has it alone.
    pub(crate) fn counts_a_kill(
        &mut self,
        dead: CharacterId,
        killer: CharacterId,
        is_murder: bool,
    ) -> i32 {
        let level = |who| {
            self.character(who)
                .map_or(0, |who| i32::from(who.life().level()))
        };
        let points = ((level(dead) - level(killer)) / 5 + 1).max(1);
        if is_murder {
            if let Some(player) = self.player_mut(killer) {
                player.kills.count = player.kills.count.saturating_add(points);
            }
            if let Some(player) = self.player_mut(dead) {
                player.kills.killed = player.kills.killed.saturating_add(1);
            }
        }
        points
    }

    /// The player who is asked about in the place of a monster that attacks. That a pet keeps to the
    /// rules of whom it follows, and as the body that this one has now, is decided here alone.
    fn owner(&self, pet: CharacterId) -> Option<CharacterId> {
        self.leader(pet)
            .filter(|who| self.character(*who).is_some_and(Character::is_player))
    }

    /// The team of this body. Both `can_pkill` and `damage` ask for its value.
    /// A nonempty text counts as 1, whatever is written in it. Zero is no team.
    pub(crate) fn team_of(&self, body: CharacterId) -> Option<Team> {
        let variables = self.variables_of(Owner::Character(body));
        match variables.get(b"ctf_team")? {
            Value::Number(n) => Team::number(*n),
            Value::Text(text) if !text.bytes().is_empty() => Some(Team::Number(1)),
            Value::Character(Some(id)) => self.character(*id).map(|_| Team::Character(*id)),
            Value::Item(Some(id)) => self.item(*id).map(|_| Team::Item(*id)),
            Value::Room(Some(id)) => Some(Team::Room(*id)),
            _ => None,
        }
    }

    fn duellist(&self, who: CharacterId) -> Option<Duellist> {
        let is = self.character(who)?;
        Some(Duellist {
            level: is.life().level(),
            guild: self.guild_of(who),
            // The server keeps it with the own body alone, and asks the shape that leads a monster.
            has_agreed: is
                .player()
                .is_some_and(|is| is.kills.flags & HAS_AGREED != 0),
            is_killer: self.has_chosen(who, PlayerFlags::PKILLER),
        })
    }
}
