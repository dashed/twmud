//! The old mage of spec_mobs.c. It draws up to its level. When there is
//! nobody to fight, it may set out after someone it hates.

use crate::fight::{Blow, gets_up};
use crate::find::is_named;
use crate::following::{Obeying, order};
use crate::random::Random;
use crate::skills::{Played, Skill};
use crate::sounds::is_deaf;
use crate::telling::Attention;
use crate::world::flags::{AffectFlags, MonsterFlags};
use crate::world::live::{CharacterId, Gone, World};
use rules::position::Position;

use super::Procedure;
use super::abilities::{Scene, calls, lets_out};
use super::habits::draw;

/// A player still present settles it immediately. With just the name, the
/// server looks for the short description among the words of that name,
/// and goes on to the next entry even when it finds someone.
fn sought(world: &World, who: CharacterId) -> Option<CharacterId> {
    let hates = world.character(who)?.feelings().hates();
    let mut last = None;
    for (name, known) in hates.people() {
        if let Some(other) = known {
            last = Some(other);
            if world.character(other).is_some_and(|is| is.is_player()) {
                break;
            }
        } else if let Some((other, _)) = world
            .characters()
            .find(|(_, other)| is_named(other.about().short_description.as_bytes(), name))
        {
            last = Some(other);
        }
    }
    last
}

/// Summoner. It looks for a blow even if the walk failed.
fn hunts(scene: &mut (impl Played + Scene), level: u8, hit: i32) -> Result<Procedure, Gone> {
    let who = scene.player();
    let here = scene.world().still_there(who)?;
    if level >= 17
        && scene.attention(who) == Attention::Away
        && !is_deaf(scene.world(), who)
        && i64::from(hit) > (i64::from(scene.most(who).hit_points) * 3) / 4
        && let Some(target) = sought(scene.world(), who)
    {
        let words = "$n utters the words 'Your ass is mine!'.";
        lets_out(scene, Skill::AstralWalk, Some(words), target);
        if let Some(room) = scene.world().room_of(who)
            && scene.world().room_of(target) == Some(room)
        {
            scene.strikes(who, target, Blow::Plain)?;
        }
        return scene.world().still_there(who).map(Procedure::Everything);
    }
    Ok(Procedure::GoesOn(here))
}

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Fight {
    blind: bool,
    shield: bool,
    higher: bool,
    hit: i32,
    most: i32,
    aggressive: bool,
    evil: bool,
    several: bool,
    in_shape: bool,
    attacked_by_target: bool,
}

#[derive(Clone, Copy)]
enum Action {
    Wait,
    Miss,
    Cast(Skill, &'static str),
    Call { charm: bool },
}

use Action::*;

impl Action {
    /// After two spells the ordinary turn goes on, even if they worked.
    fn takes_turn(self) -> bool {
        !matches!(self, Wait | Cast(Skill::DispelMagic | Skill::Teleport, _))
    }
}

impl Fight {
    fn choose(self, n: u8, random: &mut impl Random) -> Action {
        if self.blind {
            return if n > 10 {
                Cast(
                    Skill::CureBlind,
                    "$n utters the words 'Let me see the light!'.",
                )
            } else {
                Wait
            };
        }
        if self.shield && n > 6 && self.higher {
            return Cast(
                Skill::DispelMagic,
                "$n utters the words 'Use MagicAway Instant Magic Remover'.",
            );
        }
        if self.hit < self.most / 4 && n > 10 && !self.aggressive {
            return Cast(
                Skill::Teleport,
                "$n utters the words 'Whoa! I'm outta here!'",
            );
        }
        if self.hit > self.most / 2 && random.number(0, 1) != 0 {
            return self.trick(n, random);
        }
        self.attack(n, random)
    }

    fn trick(self, n: u8, random: &mut impl Random) -> Action {
        match n {
            4..=49 if random.number(0, 6) == 0 => WEB,
            6..=9 if random.number(0, 6) == 0 => {
                Cast(Skill::Weakness, "$n utters the words 'You wimp'.")
            }
            6..=9 if random.number(0, 7) == 0 => {
                Cast(Skill::Armor, "$n utters the words 'Bippety boppity Boom'.")
            }
            13..=19 if random.number(0, 7) == 0 => {
                Cast(Skill::Curse, "$n utters the words '&#%^^@%*#'.")
            }
            8..=19 if random.number(0, 5) == 0 => {
                Cast(Skill::Blindness, "$n utters the words 'yabba dabba do'.")
            }
            _ => Call {
                // Even when the other one fights back the draw comes first.
                charm: (11..40).contains(&n)
                    && random.number(0, 5) == 0
                    && !self.attacked_by_target,
            },
        }
    }

    fn attack(self, n: u8, random: &mut impl Random) -> Action {
        match n {
            0..=1 => Cast(
                Skill::ChillTouch,
                "$n utters the words 'Rather chilly eh!'.",
            ),
            2 => Cast(
                Skill::ShockingGrasp,
                "$n utters the words 'ZZZZzzzzzzTTTT'.",
            ),
            3..=4 if self.several => Cast(Skill::BurningHands, "$n utters the words 'Fwoosh!'."),
            3..=4 => WEB,
            5..=6 => Cast(Skill::Electrocute, "$n utters the words 'ZAP!'."),
            7..=9 if self.several => {
                Cast(Skill::IceStorm, "$n utters the words 'Get The Sensation!'.")
            }
            7..=9 => Cast(Skill::AcidBlast, "$n utters the words 'SPOOGE!'."),
            10..=14 if self.several => {
                Cast(Skill::FrostCloud, "$n utters the words 'Ice Ice Baby!'.")
            }
            10..=14 => Cast(Skill::Flamestrike, "$n utters the words 'Im such a Pyro!'."),
            15..=17 => Cast(
                Skill::Fireball,
                "$n utters the words 'Hasta la vista, Baby'.",
            ),
            18..=19 if self.evil => {
                Cast(Skill::EnergyDrain, "$n utters the words 'slllrrrrrrpppp'.")
            }
            18..=33 if self.several => Cast(
                Skill::Fireball,
                "$n utters the words 'Hasta La Vista, Baby!'.",
            ),
            18..=33 => Cast(Skill::ElectricFire, "$n utters the words 'ZOT!'."),
            _ if self.in_shape && random.number(1, 3) != 2 => Miss,
            _ if self.several => Cast(Skill::LavaStorm, "$n utters the words 'Burn hard baby!'."),
            _ => Cast(Skill::Disintegrate, "$n utters the words 'disrupt'."),
        }
    }
}

const WEB: Action = Cast(Skill::Web, "$n utters the words 'Icky Sticky!'.");

/// A charm already on the other one also counts. The first order is
/// followed by the summoning in either case.
fn tries_to_charm(scene: &mut (impl Played + Obeying), target: CharacterId) {
    let who = scene.player();
    let words = "$n utters the words 'You are getting sleepy'.";
    lets_out(scene, Skill::Charm, Some(words), target);
    let world = scene.world();
    if world.is_charmed(target)
        && let Some(is) = world.character(target)
    {
        let name = is.about().short_description.as_bytes();
        let line = if world.opponent(target).is_some() {
            [name, b" remove all"].concat()
        } else if let Some(foe) = world.opponent(who).and_then(|id| world.character(id)) {
            [name, b" kill ", foe.about().short_description.as_bytes()].concat()
        } else {
            return;
        };
        // semguard: -commands-through-interpret -- the mage calls do_order directly after the spell
        order(scene, who, &line);
    }
}

pub(super) fn turn(scene: &mut (impl Played + Obeying + Scene)) -> Result<Procedure, Gone> {
    let who = scene.player();
    let world = scene.world();
    let here = world.still_there(who)?;
    if !world.is_awake(who) {
        return Ok(Procedure::GoesOn(here));
    }
    let is = world.character(who).ok_or(Gone)?;
    let hit = is.life().hit_points();
    let level = is.life().level();
    let Some(target) = world.opponent(who) else {
        return hunts(scene, level, hit);
    };
    if is.life().position().is_below(Position::Fighting) {
        gets_up(scene, who);
        return Ok(Procedure::Everything(here));
    }
    if is_deaf(world, who) {
        return Ok(Procedure::GoesOn(here));
    }
    let flags = world.flags_of(target).unwrap_or_default().affected;
    let fight = Fight {
        blind: world
            .flags_of(who)
            .unwrap_or_default()
            .affected
            .has(AffectFlags::BLIND),
        shield: flags.has(AffectFlags::SANCTUARY) || flags.has(AffectFlags::FIRESHIELD),
        higher: level > world.level_of(target),
        hit,
        most: scene.most(who).hit_points,
        aggressive: is.traits().flags.has(MonsterFlags::AGGRESSIVE),
        evil: is.traits().alignment <= -350,
        several: world.attackers(who).count() > 2,
        in_shape: is.is_shape(),
        attacked_by_target: world.opponent(target) == Some(who),
    };
    let n = draw(scene, level);
    let action = fight.choose(n, scene.random());
    match action {
        Cast(spell, words) => {
            let on = match spell {
                Skill::CureBlind | Skill::Teleport | Skill::Armor => who,
                _ => target,
            };
            lets_out(scene, spell, Some(words), on);
        }
        Call { charm } => {
            if charm {
                tries_to_charm(scene, target);
                scene.world().still_there(who)?;
            }
            calls(
                scene,
                Skill::MonsterSummoning,
                "$n utters the words 'Here boy!'.",
                target,
            );
        }
        Wait | Miss => (),
    }
    let here = scene.world().still_there(who)?;
    Ok(if action.takes_turn() {
        Procedure::Everything(here)
    } else {
        Procedure::GoesOn(here)
    })
}

#[cfg(kani)]
mod proofs {
    use super::*;

    struct Any;

    impl Random for Any {
        fn number(&mut self, from: i32, to: i32) -> i32 {
            assert!(from <= to);
            kani::any_where(|n| from <= *n && *n <= to)
        }

        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("the mage uses number")
        }
    }

    /// The first urgent need wins. A failed high spell can use up
    /// a turn but dispelling and getting away never do.
    #[kani::proof]
    fn urgency_and_the_rest_of_the_turn() {
        let n: u8 = kani::any();
        let fight: Fight = kani::any();
        let did = fight.choose(n, &mut Any);
        let dispels = !fight.blind && fight.shield && fight.higher && n >= 7;
        let leaves =
            !fight.blind && !dispels && n >= 11 && !fight.aggressive && fight.hit < fight.most / 4;
        assert_eq!(matches!(did, Wait), fight.blind && n <= 10);
        assert_eq!(
            matches!(did, Cast(Skill::CureBlind, _)),
            fight.blind && n >= 11
        );
        assert_eq!(matches!(did, Cast(Skill::DispelMagic, _)), dispels);
        assert_eq!(matches!(did, Cast(Skill::Teleport, _)), leaves);
        assert_eq!(
            did.takes_turn(),
            !(dispels || leaves || fight.blind && n <= 10)
        );
        if let Call { charm: true } = did {
            assert!(!fight.attacked_by_target && (11..=39).contains(&n));
        }
        if matches!(did, Miss) {
            assert!(fight.in_shape && n >= 34);
        }
        kani::cover!(dispels && fight.hit < fight.most / 4 && !fight.aggressive && n > 10);
        kani::cover!(leaves && n == 11);
        kani::cover!(matches!(did, Miss));
        kani::cover!(matches!(did, Call { charm: true }));
    }
}
