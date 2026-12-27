//! Whom a monster picks when it attacks whomever it meets: `FindVictim` and `FindMetaVictim` in fight.c.

use super::{Procedure, is_like};
use crate::class::Class;
use crate::fight::{Blow, Strikes};
use crate::sight::{View, can_see};
use crate::world::flags::{AffectFlags, MonsterFlags, PlayerFlags};
use crate::world::live::{CharacterId, Gone, Kind, World};

/// Whom it attacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prey {
    /// `ACT_AGGRESSIVE`
    Players,
    /// Everybody of another sort, monsters too: `ACT_META_AGG`.
    OtherRaces,
}

impl Prey {
    /// The one whom it fights already, or whoever annoys it or wants to be attacked, or else the one for
    /// whose classes it cares most: the last one of them.
    pub fn find(self, scene: &impl View, who: CharacterId) -> Option<CharacterId> {
        let world = scene.world();
        let is = world.character(who)?;
        let ways = is.traits().flags;
        let wants = match self {
            Prey::Players => MonsterFlags::AGGRESSIVE,
            Prey::OtherRaces => MonsterFlags::META_AGG,
        };
        let here = world.room_of(who)?;
        if !ways.has(wants) {
            return None;
        }
        if let Some(whom) = world.opponent(who) {
            return Some(whom);
        }
        // A player attacks nobody by themselves, whatever shape they have.
        if is.is_player() || world.is_charmed(who) {
            return None;
        }
        let taste = Taste::of(world.numbers_of(who)?.intelligence);
        let mut best = None;
        for whom in world.people(here) {
            if !self.minds(scene, who, whom) {
                continue;
            }
            let comes_first = match self {
                Prey::Players => marked_monster(world, whom, MonsterFlags::ANNOYING),
                Prey::OtherRaces => ways.has(MonsterFlags::WIMPY) && !world.is_awake(whom),
            };
            if comes_first || world.has_chosen(whom, PlayerFlags::AGGR) {
                return Some(whom);
            }
            let is_player = world
                .character(whom)
                .is_some_and(|is| is.kind() == Kind::Player);
            if self == Prey::Players && !is_player {
                continue;
            }
            let value = taste.value(self, world, whom);
            if best.is_none_or(|(most, _)| value >= most) {
                best = Some((value, whom));
            }
        }
        best.map(|(_, whom)| whom)
    }

    /// Whether it would attack them at all.
    fn minds(self, scene: &impl View, who: CharacterId, whom: CharacterId) -> bool {
        let world = scene.world();
        // What costs most comes last.
        who != whom
            && world.leader(who) != Some(whom)
            && !world.are_grouped(who, whom)
            && !world.has_chosen(whom, PlayerFlags::NOHASSLE)
            && !is_sneaking(world, whom)
            && !world.is_a_pool(whom)
            && match self {
                Prey::Players => world.may_attack(who, whom).is_ok(),
                Prey::OtherRaces => !is_like(world, who, whom),
            }
            && can_see(scene, who, whom)
    }
}

fn is_sneaking(world: &World, who: CharacterId) -> bool {
    world
        .flags_of(who)
        .is_some_and(|flags| flags.affected.has(AffectFlags::SNEAK))
}

/// AGGRESSIVE in spec_mobs.c. The black knight and the antipaladin patrol go
/// for the first visible player. It is the attacker whose steps count here.
pub(super) fn ambush(
    scene: &mut (impl View + Strikes),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let Some(room) = world
        .room_of(who)
        .filter(|_| world.is_awake(who) && world.opponent(who).is_none())
    else {
        return Ok(Procedure::GoesOn(here));
    };
    let players = world
        .people(room)
        .filter(|&other| {
            world.character(other).is_some_and(|is| is.is_player()) && can_see(scene, who, other)
        })
        .map(|other| (other, world.chosen(other)));
    let Some(whom) = first_player(who, is_sneaking(world, who), players) else {
        return Ok(Procedure::GoesOn(here));
    };
    scene
        .strikes(who, whom, Blow::Plain)
        .map(Procedure::Everything)
}

fn first_player<I: PartialEq>(
    who: I,
    sneaks: bool,
    visible: impl Iterator<Item = (I, PlayerFlags)>,
) -> Option<I> {
    if sneaks {
        return None;
    }
    for (other, flags) in visible {
        if who != other && !flags.has(PlayerFlags::NOHASSLE) {
            return Some(other);
        }
    }
    None
}

fn marked_monster(world: &World, who: CharacterId, flag: MonsterFlags) -> bool {
    let who = world.character(who);
    who.is_some_and(|who| who.traits().flags.has(flag))
}

pub fn is_paladin(world: &World, who: CharacterId) -> bool {
    world.has_class(who, Class::Paladin)
}

/// How much it cares for whoever fights, heals, casts and steals. The cleverer it is, the more it cares
/// for those who cast, and the less for those who stand in front.
#[derive(Clone, Copy, Debug)]
struct Taste {
    fighters: i32,
    clerics: i32,
    thieves: i32,
    casters: i32,
}

impl Taste {
    fn of(intelligence: i8) -> Taste {
        let [fighters, clerics, thieves, casters] = match intelligence {
            0..=3 => [6, 1, 4, 1],
            4..=9 => [3, 2, 3, 2],
            10..=12 => [2, 3, 3, 3],
            13..=15 => [2, 4, 2, 4],
            // Below 0 as well: whoever is made more stupid than that picks as the cleverest do.
            _ => [1, 5, 1, 5],
        };
        Taste {
            fighters,
            clerics,
            thieves,
            casters,
        }
    }

    fn value(self, prey: Prey, world: &World, whom: CharacterId) -> i32 {
        let has = |class| world.has_class(whom, class);
        let fights = if has(Class::Warrior) || has(Class::Paladin) {
            2
        } else {
            i32::from(has(Class::Ranger))
        };
        let casts = if has(Class::Mage) || has(Class::Psionicist) {
            2
        } else {
            i32::from(has(Class::Shifter) || has(Class::Druid))
        };
        // Who attacks other monsters as well does not mind thieves.
        let steals = i32::from(prey == Prey::Players && has(Class::Thief));
        fights * self.fighters
            + i32::from(has(Class::Cleric)) * self.clerics
            + steals * self.thieves
            + casts * self.casters
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(6)]
    fn first_player_it_may_attack() {
        let flags: [u64; 4] = kani::any();
        let seen: [bool; 4] = kani::any();
        let who = usize::from(kani::any::<u8>() % 5);
        let sneaks: bool = kani::any();
        let people = flags
            .into_iter()
            .enumerate()
            .filter_map(|(i, f)| seen[i].then_some((i, PlayerFlags(f))));
        let victim = first_player(who, sneaks, people);
        let free = |i: usize| seen[i] && flags[i] & (1 << 5) == 0 && i != who;
        let expected = if sneaks {
            None
        } else if free(0) {
            Some(0)
        } else if free(1) {
            Some(1)
        } else if free(2) {
            Some(2)
        } else if free(3) {
            Some(3)
        } else {
            None
        };
        assert!(victim == expected);
        kani::cover!(sneaks && free(0) && victim.is_none(), "the attacker sneaks");
        kani::cover!(free(0) && free(1) && victim == Some(0), "first in the room");
        kani::cover!(
            who == 1 && seen[0] && seen[1] && !seen[2] && victim == Some(3),
            "passes over a protected player, itself and one unseen"
        );
        kani::cover!(
            who == 0 && seen[0] && victim.is_none() && !sneaks,
            "a shape never strikes itself"
        );
    }
}
