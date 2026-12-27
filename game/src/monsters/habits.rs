//! Monsters that do the same in each round of a fight: they let out a spell, and those around see something
//! before it. Each of these procedures in spec_mobs.c is a row of [`of`].

use crate::effects::race::UNDEAD;
use crate::fight::{gets_up, hated};
use crate::random::Random;
use crate::sight::can_see;
use crate::skills::Skill;
use crate::sounds::is_deaf;
use crate::spells::monster_casts;
use crate::spells::working::{Around, Fate, is_around};
use crate::telling::{Act, Telling, To};
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, Gone};
use rules::position::Position;

use super::Procedure;
use super::abilities::{Scene, enemy_of, least_level};
use super::procedures::Compiled;

/// What one of these does in each round.
pub(super) struct Habit {
    against: Against,
    /// Whoever sits or rests gets up instead.
    gets_up: GetsUp,
    /// It does not need an enemy for that.
    even_in_peace: bool,
    does: Does,
}

enum Against {
    /// Whom it fights.
    Opponent,
    /// A possessed corpse looks for other undead in the absence of an enemy.
    Possessed,
    /// Whom it would attack, too.
    Anybody,
    /// Itself when badly wounded, even in peace.
    Hurt,
}

enum GetsUp {
    Everybody,
    /// A player in this shape stays down, and does nothing.
    Monsters,
}

enum Does {
    /// Just the spell, without a warning.
    Casts(Skill),
    /// The best of these spells for its level, or another one if it has more than one enemy and the level for
    /// that. Everybody else sees this, the enemy as well.
    Best(&'static str, Spells, Option<Skill>),
    /// Everybody else sees the first, and the enemy the second.
    Touches([&'static str; 2], Skill),
    /// It draws a number up to its level, and this has the text and the spell for it.
    Draws(fn(u8, HasSanctuary) -> (&'static str, Skill)),
    /// Looks for somebody it hates first. It may help itself instead.
    Prays,
}

/// The first one it casts even without the level for it.
struct Spells(Skill, &'static [Skill]);

struct HasSanctuary(bool);

const TOUCH: [&str; 2] = ["$n touches $N!", "$n touches you!"];

impl Habit {
    const fn new(does: Does) -> Habit {
        Habit {
            against: Against::Opponent,
            gets_up: GetsUp::Monsters,
            even_in_peace: false,
            does,
        }
    }

    /// An elemental knows one spell, and a player in such a shape gets up like a monster.
    const fn of_an_elemental(says: &'static str, spell: Skill) -> Habit {
        Habit {
            gets_up: GetsUp::Everybody,
            ..Habit::new(Does::Best(says, Spells(spell, &[]), None))
        }
    }
}

/// None if this procedure is no such thing, or needs a spell that nothing here can do yet.
pub(super) const fn of(procedure: Compiled) -> Option<Habit> {
    Some(match procedure {
        Compiled::Acidcaster => Habit::new(Does::Best(
            "$n calls upon $s acidic abilities!",
            Spells(Skill::AcidBlast, &[]),
            Some(Skill::AcidRain),
        )),
        Compiled::Energycaster => Habit::new(Does::Best(
            "$n calls upon $s enegetic abilities!",
            Spells(
                Skill::EnergyDrain,
                &[
                    Skill::Rupture,
                    Skill::Implode,
                    Skill::Wither,
                    Skill::VampyricTouch,
                    Skill::Disintegrate,
                ],
            ),
            None,
        )),
        Compiled::Poisoncaster => Habit::new(Does::Best(
            "$n calls upon $s toxic abilities!",
            Spells(Skill::Poison, &[Skill::Paralyze]),
            Some(Skill::PoisonGas),
        )),
        Compiled::Coldcaster => Habit::new(Does::Best(
            "$n calls upon $s cold abilities!",
            Spells(Skill::ChillTouch, &[Skill::FrostCloud]),
            Some(Skill::IceStorm),
        )),
        Compiled::Firecaster => Habit::new(Does::Best(
            "$n draws upon $s fiery powers!",
            Spells(
                Skill::BurningHands,
                &[Skill::FireWind, Skill::Flamestrike, Skill::Fireball],
            ),
            Some(Skill::LavaStorm),
        )),
        Compiled::Eleccaster => Habit::new(Does::Best(
            "$n calls upon $s electric abilities!",
            Spells(
                Skill::ShockingGrasp,
                &[Skill::Electrocute, Skill::ElectricFire],
            ),
            Some(Skill::ChainElectrocution),
        )),
        Compiled::FireElemental => Habit::of_an_elemental(
            "$n draws upon its abilities and unleashes a lava storm!",
            Skill::LavaStorm,
        ),
        Compiled::WaterElemental => Habit::of_an_elemental(
            "$n draws upon its abilities and unleashes a geyser!",
            Skill::Geyser,
        ),
        Compiled::AirElemental => Habit::of_an_elemental(
            "$n draws upon its abilities and unleashes a windstorm!",
            Skill::WindStorm,
        ),
        Compiled::EarthElemental => Habit::of_an_elemental(
            "$n draws upon its abilities and ulneashes and earthquake!",
            Skill::Earthquake,
        ),
        Compiled::WebSlinger => Habit::new(Does::Touches(
            [
                "$n throws sticky webs at $N!",
                "$n throws sticky webs at you!",
            ],
            Skill::Web,
        )),
        Compiled::PossessionMob => Habit {
            against: Against::Possessed,
            gets_up: GetsUp::Everybody,
            ..Habit::new(Does::Best(
                "$n laughs insanely and reaches out with a clawed black hand!",
                Spells(Skill::VampyricTouch, &[]),
                None,
            ))
        },
        Compiled::Vampire => Habit::new(Does::Casts(Skill::VampyricTouch)),
        Compiled::Ghoul => Habit::new(Does::Touches(TOUCH, Skill::Paralyze)),
        Compiled::Shadow => Habit::new(Does::Touches(TOUCH, Skill::ChillTouch)),
        Compiled::CarrionCrawler => Habit {
            against: Against::Anybody,
            ..Habit::new(Does::Touches(TOUCH, Skill::Paralyze))
        },
        Compiled::Blink => Habit {
            against: Against::Hurt,
            gets_up: GetsUp::Monsters,
            even_in_peace: true,
            does: Does::Best("$n blinks!", Spells(Skill::Teleport, &[]), None),
        },
        Compiled::Snake => Habit {
            even_in_peace: true,
            ..Habit::new(Does::Touches(
                ["$n strikes at $N!", "$n strikes at you!"],
                Skill::Poison,
            ))
        },
        Compiled::GenericCleric => Habit {
            gets_up: GetsUp::Everybody,
            even_in_peace: true,
            ..Habit::new(Does::Prays)
        },
        Compiled::MagicUser2 => Habit {
            gets_up: GetsUp::Everybody,
            // The server has a Fireshield here, for a mage that goes for somebody else than its opponent. It
            // never does: `FindVictim` gives it the opponent.
            ..Habit::new(Does::Draws(drawn_by_a_mage))
        },
        _ => return None,
    })
}

pub(super) fn draw(scene: &mut impl Scene, level: u8) -> u8 {
    u8::try_from(scene.random().number(0, level.into())).unwrap_or(level)
}

/// `generic_cleric` in spec_mobs.c. Zero counts as one. From fifteen
/// on there is another draw outside when the sky allows lightning.
fn prayer(drawn: u8, lightning: impl FnOnce() -> bool) -> (&'static str, Skill) {
    if drawn >= 15 && lightning() {
        return (
            "$n utters the words 'Here Lightning!'.",
            Skill::CallLightning,
        );
    }
    match drawn {
        0..=1 => (
            "$n utters the words 'Getting Hot in Here!'.",
            Skill::Flamestrike,
        ),
        2 => ("$n utters the words 'Dispel Magic'.", Skill::DispelMagic),
        3 => ("$n utters the words 'Moo ha ha!'.", Skill::HarmfulTouch),
        4 | 11 | 13..=21 => ("$n utters the words 'What a Rush!'.", Skill::Heal),
        5 => ("$n utters the words 'Dispel Magic!'.", Skill::DispelMagic),
        6 => (
            "$n utters the words 'Getting Cold in Here!'.",
            Skill::FrostCloud,
        ),
        7 => ("$n utters the words 'Freeze!'.", Skill::IceStorm),
        8 => ("$n utters the words 'Rot!'.", Skill::Wither),
        9 => ("$n utters the words 'Erupt!'.", Skill::Rupture),
        10 => ("$n utters the words 'Crush!'.", Skill::Implode),
        12 => ("$n utters the words 'Help me Gods!'.", Skill::Sanctuary),
        22..=33 => ("$n utters the words 'Hurts, doesn't it?'.", Skill::Implode),
        _ => ("$n utters the words 'disrupt'.", Skill::Disintegrate),
    }
}

fn drawn_by_a_mage(drawn: u8, HasSanctuary(is_safe): HasSanctuary) -> (&'static str, Skill) {
    match drawn {
        0..=1 => ("$n utters the words 'Chill Touch'.", Skill::ChillTouch),
        2 => (
            "$n utters the words 'Shocking Grasp'.",
            Skill::ShockingGrasp,
        ),
        3..=4 => ("$n utters the words 'Frost Cloud'.", Skill::FrostCloud),
        5 => ("$n utters the words 'Burning Hands'.", Skill::BurningHands),
        6 if is_safe => ("$n utters the words 'Acid Blast'.", Skill::AcidBlast),
        6 => ("$n utters the words 'Dispel Magic'.", Skill::DispelMagic),
        7 => ("$n utters the words 'electrocute'.", Skill::Electrocute),
        8 => ("$n utters the words 'Fire Wind'.", Skill::FireWind),
        9 => ("$n utters the words 'Electric Fire'.", Skill::ElectricFire),
        10..=17 => ("$n utters the words 'Flamestrike'.", Skill::Flamestrike),
        18..=26 => ("$n utters the words 'Fireball'.", Skill::Fireball),
        _ => ("$n utters the words 'Lava Storm'.", Skill::LavaStorm),
    }
}

/// The one of the highest level that it may cast, and the first one if it may cast none: `choose_best`. Of
/// two of one level it is the first one.
fn best_of(Spells(first, others): &Spells, level: u8) -> Skill {
    let (mut best, mut minimum) = (*first, least_level(*first));
    for &spell in *others {
        let least = least_level(spell);
        if least <= level && least > minimum {
            best = spell;
            minimum = least;
        }
    }
    best
}

/// It has a turn, or a round of its fight.
pub(super) fn turn(
    scene: &mut impl Scene,
    who: CharacterId,
    habit: Habit,
) -> Result<Procedure, Gone> {
    let (enemy, spell) = match prepares(scene, who, habit)? {
        Prepared::Casts(spell, enemy) => (enemy, spell),
        Prepared::Ends(turn) => return Ok(turn),
    };
    let _: Fate = monster_casts(scene, who, spell, enemy);
    scene.world().still_there(who).map(Procedure::Everything)
}

/// In spec_mobs.c the dog compares its hit points with the whole number
/// left after division. With 100 as its limit it stays at 33.
fn blinks(hit: i32, most: i32) -> bool {
    hit < most / 3
}

/// A possessed corpse takes its opponent as it stands. When
/// alone it seeks the first visible undead with no trust. An
/// immortal monster still qualifies. Neither may fight in peace.
fn for_a_spirit<Who: Copy + Eq>(
    peaceful: bool,
    who: Who,
    fighting: Option<Who>,
    mut around: impl Iterator<Item = (Who, i16, bool, bool)>,
) -> Option<Who> {
    if peaceful {
        return None;
    }
    fighting.or_else(|| {
        around.find_map(|(other, race, god, visible)| {
            (who != other && race == UNDEAD && !god && visible).then_some(other)
        })
    })
}

enum Prepared {
    /// This at that one, and it has been seen to.
    Casts(Skill, CharacterId),
    Ends(Procedure),
}

fn prepares(scene: &mut impl Scene, who: CharacterId, habit: Habit) -> Result<Prepared, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if !world.is_awake(who) {
        return Ok(Prepared::Ends(Procedure::GoesOn(here)));
    }
    let enemy = match habit.against {
        Against::Opponent => world.opponent(who),
        Against::Possessed => {
            let people = world
                .people(world.room_of(who).ok_or(Gone)?)
                .filter_map(|other| {
                    let is = world.character(other)?;
                    let god = is.player().is_some_and(|player| player.is_god());
                    Some((other, is.traits().race, god, can_see(scene, who, other)))
                });
            for_a_spirit(
                scene.is_peaceful_around(who),
                who,
                world.opponent(who),
                people,
            )
        }
        Against::Anybody => enemy_of(scene, who),
        Against::Hurt => {
            let hit = world.character(who).ok_or(Gone)?.life().hit_points();
            blinks(hit, scene.most(who).hit_points).then_some(who)
        }
    };
    if enemy.is_none() && !habit.even_in_peace {
        return Ok(Prepared::Ends(Procedure::GoesOn(here)));
    }
    let is = scene.world().character(who).ok_or(Gone)?;
    let level = is.life().level();
    let position = is.life().position().number();
    if position < Position::Fighting as i8 {
        if is.is_player() && !matches!(habit.gets_up, GetsUp::Everybody) {
            return Ok(Prepared::Ends(Procedure::GoesOn(here)));
        }
        gets_up(scene, who);
        return Ok(Prepared::Ends(Procedure::Everything(here)));
    }
    let Some(enemy) = enemy else {
        return Ok(Prepared::Ends(Procedure::GoesOn(here)));
    };
    // Only after finding somebody and getting to its feet.
    if matches!(habit.against, Against::Possessed) && scene.random().number(1, 3) == 1 {
        return Ok(Prepared::Ends(Procedure::GoesOn(here)));
    }
    let spell = match habit.does {
        Does::Best(says, spells, against_many) => {
            scene.act(&Act::new(says, who).hidden(), To::Room);
            let has_many = scene.world().attackers(who).count() > 1;
            let suits = |spell: &Skill| has_many && level >= least_level(*spell);
            against_many
                .filter(suits)
                .unwrap_or_else(|| best_of(&spells, level))
        }
        Does::Casts(spell) => spell,
        Does::Touches([others, theirs], spell) => {
            scene.act(&Act::new(others, who).towards(enemy).hidden(), To::Room);
            scene.act(&Act::new(theirs, who).towards(enemy).hidden(), To::Other);
            spell
        }
        Does::Prays => {
            if position != Position::Fighting as i8 || is_deaf(scene.world(), who) {
                return Ok(Prepared::Ends(Procedure::GoesOn(here)));
            }
            let victim = hated(scene, who).unwrap_or(enemy);
            let drawn = draw(scene, level);
            // The server compares no healing chance with this draw.
            // It asks only whether the number from one up is nonzero.
            if scene.random().number(1, level.into()) == 0 {
                return Ok(Prepared::Ends(Procedure::Everything(here)));
            }
            let (says, spell) = prayer(drawn, || {
                is_around(scene, who, Around::Outdoors)
                    && is_around(scene, who, Around::Rain)
                    && scene.random().number(0, 5) == 0
            });
            if spell == Skill::CallLightning {
                scene.act(&Act::new("$n whistles.", who).hidden(), To::Room);
            }
            scene.act(&Act::new(says, who).hidden(), To::Room);
            let target = match spell {
                Skill::Heal | Skill::Sanctuary => who,
                _ => victim,
            };
            return Ok(Prepared::Casts(spell, target));
        }
        Does::Draws(has) => {
            let drawn = draw(scene, level);
            let flags = scene.world().flags_of(enemy).unwrap_or_default();
            let is_safe = HasSanctuary(flags.affected.has(AffectFlags::SANCTUARY));
            let (says, spell) = has(drawn, is_safe);
            scene.act(&Act::new(says, who).hidden(), To::Room);
            spell
        }
    };
    Ok(Prepared::Casts(spell, enemy))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(5)]
    fn a_spirit_prefers_its_enemy_then_the_first_undead() {
        let peaceful: bool = kani::any();
        let fights: bool = kani::any();
        let first: i16 = kani::any();
        let god: bool = kani::any();
        let sees: bool = kani::any();
        let second: bool = kani::any();
        let people = [
            (0u8, UNDEAD, false, true),
            (1, first, god, sees),
            (2, UNDEAD, false, second),
        ];
        let mut looked = false;
        let around = people.into_iter().inspect(|_| looked = true);
        let target = for_a_spirit(peaceful, 0, fights.then_some(3), around);
        assert!(looked == (!peaceful && !fights));
        if peaceful {
            assert!(target.is_none());
        } else if fights {
            assert!(target == Some(3));
        } else if first == 25 && sees && !god {
            assert!(target == Some(1));
        } else if second {
            assert!(target == Some(2));
        } else {
            assert!(target.is_none());
        }
        kani::cover!(target == Some(1) && second, "first of two");
        kani::cover!(
            target == Some(2) && god && first == 25 && sees,
            "passes a god"
        );
        kani::cover!(target == Some(3) && second, "prefers its enemy");
        kani::cover!(peaceful && fights, "a fight in peace");
        kani::cover!(!peaceful && target.is_none(), "only itself");
    }

    #[kani::proof]
    fn lightning_can_replace_a_prayer_from_fifteen_on() {
        let drawn: u8 = kani::any();
        let allows: bool = kani::any();
        let mut asked = false;
        let (_, spell) = prayer(drawn, || {
            asked = true;
            allows
        });
        let tries = drawn > 14;
        assert!(asked == tries);
        let strikes = tries && allows;
        assert!((spell == Skill::CallLightning) == strikes);
        let heals = drawn == 4 || drawn == 11 || (drawn > 12 && drawn < 22);
        assert!((spell == Skill::Heal) == (heals && !strikes));
        assert!((spell == Skill::Sanctuary) == (drawn == 12));
        assert!((spell == Skill::Flamestrike) == (drawn < 2));
        assert!((spell == Skill::Disintegrate) == (drawn > 33 && !strikes));
        kani::cover!(
            drawn == 14 && allows && spell == Skill::Heal,
            "too low for lightning"
        );
        kani::cover!(
            drawn == 15 && spell == Skill::CallLightning,
            "lightning instead of healing"
        );
        kani::cover!(drawn == 21 && spell == Skill::Heal, "the last healing");
        kani::cover!(
            drawn == 22 && spell == Skill::Implode,
            "the first of the later implosions"
        );
    }

    #[kani::proof]
    fn blinks_below_the_last_whole_third() {
        let hit: i32 = kani::any();
        let most: i32 = kani::any();
        kani::assume(most >= 1);
        let away = blinks(hit, most);
        assert!(away == ((i64::from(hit) + 1) * 3 <= i64::from(most)));
        kani::cover!(hit == 32 && most == 100 && away, "just below");
        kani::cover!(hit == 33 && most == 100 && !away, "a remainder of one");
        kani::cover!(hit == 33 && most == 101 && !away, "a remainder of two");
        kani::cover!(hit == 33 && most == 99 && !away, "exactly one third");
    }

    /// Whatever its level is: only the first spell of a table is cast without the level for it, and nothing
    /// that it may cast is harder to learn than what it casts. The first
    /// spell at the chosen level wins a tie.
    #[kani::proof]
    #[kani::unwind(13)]
    fn nothing_better_is_left_for_its_level() {
        let level: u8 = kani::any();
        let procedures = [
            Compiled::Acidcaster,
            Compiled::Energycaster,
            Compiled::Poisoncaster,
            Compiled::Coldcaster,
            Compiled::Firecaster,
            Compiled::Eleccaster,
        ];
        let at: usize = kani::any();
        kani::assume(at < procedures.len());
        let procedure = procedures[at];
        let Some(Habit {
            does: Does::Best(_, spells, _),
            ..
        }) = of(procedure)
        else {
            unreachable!("it has a table of spells");
        };
        let casts = best_of(&spells, level);
        let Spells(first, others) = spells;
        kani::cover!(casts == first, "the first one");
        kani::cover!(casts != first, "a better one");
        // The first one always competes. The choice beats each earlier contender
        // outright, and ties or beats each later one.
        let mut earlier = None;
        let mut chosen = None;
        for &spell in [&first].into_iter().chain(others) {
            let need = least_level(spell);
            if spell != first && need > level {
                assert_ne!(spell, casts);
            } else if let Some(selected) = chosen {
                assert!(need <= selected);
            } else if spell == casts {
                assert!(earlier.is_none_or(|higher| higher < need));
                chosen = Some(need);
            } else {
                earlier = Some(need.max(earlier.unwrap_or_default()));
            }
        }
        assert!(chosen.is_some());
        kani::cover!(
            casts == Skill::EnergyDrain && level >= least_level(Skill::Wither),
            "the first tie"
        );
        kani::cover!(
            casts == Skill::VampyricTouch && level >= least_level(Skill::Disintegrate),
            "a later tie"
        );
    }
}
