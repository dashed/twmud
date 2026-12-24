//! Whom a monster picks when it attacks whomever it meets: `FindVictim` and `FindMetaVictim` in fight.c.

use super::{Scene, is_like};
use crate::class::Class;
use crate::sight::can_see;
use crate::world::flags::{AffectFlags, MonsterFlags, PlayerFlags};
use crate::world::live::{CharacterId, Kind, World};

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
    pub fn find(self, scene: &impl Scene, who: CharacterId) -> Option<CharacterId> {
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
        if world.is_charmed(who) {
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
            if comes_first || is_marked(world, whom, PlayerFlags::AGGR) {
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
    fn minds(self, scene: &impl Scene, who: CharacterId, whom: CharacterId) -> bool {
        let world = scene.world();
        let is_sneaking = |whom| {
            let flags = world.flags_of(whom);
            flags.is_some_and(|flags| flags.affected.has(AffectFlags::SNEAK))
        };
        can_see(scene, who, whom)
            && who != whom
            && world.leader(who) != Some(whom)
            && !world.are_grouped(who, whom)
            && !is_marked(world, whom, PlayerFlags::NOHASSLE)
            && !is_sneaking(whom)
            && !marked_monster(world, whom, MonsterFlags::LIQUID)
            && match self {
                Prey::Players => scene.may_attack(who, whom),
                Prey::OtherRaces => !is_like(world, who, whom),
            }
    }
}

/// Whether they have this for themselves. No monster has.
pub fn is_marked(world: &World, who: CharacterId, flag: PlayerFlags) -> bool {
    let player = world.character(who).and_then(|who| who.player());
    player.is_some_and(|player| player.settings.flags.has(flag))
}

fn marked_monster(world: &World, who: CharacterId, flag: MonsterFlags) -> bool {
    let who = world.character(who);
    who.is_some_and(|who| who.traits().flags.has(flag))
}

pub fn is_paladin(world: &World, who: CharacterId) -> bool {
    has_class(world, who, Class::Paladin)
}

/// `HasClass`
fn has_class(world: &World, who: CharacterId, class: Class) -> bool {
    let classes = world.classes_of(who);
    classes.is_some_and(|classes| classes.set.has(class))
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
        let has = |class| has_class(world, whom, class);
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
