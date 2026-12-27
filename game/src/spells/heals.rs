//! Spells that give hit points, mana and movement back, or take them from one for another.
//!
//! How much somebody can have is the business of [`recovery`], what they have that of the world, and
//! what a healer learns that of [`learning`].

use crate::channels::log::all_gods_read;
use rules::position::Position;

use super::saving::Saving;
use super::working::{
    Fate, Magic, People, Source, Working, also, classes_of, has_gone, is_god, is_undead, is_under,
    level_of, reads, saves, show, show_actor, turns_on,
};
use crate::class::Class;
use crate::fight::Means;
use crate::learning;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::recovery::{amounts::Body, body};
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::code::Coded;
use crate::world::flags::{Immunities, MonsterFlags, RoomFlags};
use crate::world::live::{CharacterId, Condition, World};
use crate::world::template::Immunity;

/// One of the four spells that heal wounds. The undead are hurt by them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heals {
    /// What it cures besides, before anything else.
    pub cures: &'static [Skill],
    /// A cleric throws a die with so many sides for each of their levels, and heals at least `least`.
    pub sides: i32,
    pub least: i32,
    /// Everybody else heals this.
    pub others: Others,
    /// How much of it each point is worth to a cleric, as experience.
    pub worth: i32,
    pub own: &'static str,
    pub around: &'static str,
}

/// What somebody heals who is no cleric.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Others {
    Dice(i32, i32),
    Points(i32),
}

const CURE_LIGHT: Heals = Heals {
    cures: &[],
    sides: 1,
    least: 10,
    others: Others::Dice(2, 3),
    worth: 4,
    own: "You feel a little better.\n\r",
    around: "$n feels a little better.",
};

const CURE_SERIOUS: Heals = Heals {
    cures: &[],
    sides: 2,
    least: 25,
    others: Others::Points(25),
    worth: 3,
    own: "You feel better.\n\r",
    around: "$n feels better.",
};

const CURE_CRITIC: Heals = Heals {
    cures: &[],
    sides: 3,
    least: 50,
    others: Others::Points(50),
    worth: 2,
    own: "You feel much better.\n\r",
    around: "$n feels much better.",
};

/// The level of a potion counts for whoever drinks it, cleric or not.
const HEAL: Heals = Heals {
    cures: &[Skill::CureBlind, Skill::RemovePoison],
    sides: 4,
    least: 100,
    others: Others::Points(100),
    worth: 1,
    own: "A warm feeling fills your body.\n\r",
    around: "$n is healed.",
};

/// The undead lose so many times what the others would get.
const HURTS: i32 = 4;

impl Heals {
    /// What it heals: by the level of a cleric or of a potion, or for everybody else.
    fn points(&self, level: Option<u8>, random: &mut impl Random) -> i32 {
        match (level, self.others) {
            (Some(level), _) => self.least.max(random.dice(level.into(), self.sides)),
            (None, Others::Dice(dice, sides)) => random.dice(dice, sides),
            (None, Others::Points(points)) => points,
        }
    }
}

pub(super) const fn of(spell: Skill) -> Option<&'static Heals> {
    Some(match spell {
        Skill::CureLight => &CURE_LIGHT,
        Skill::CureSerious => &CURE_SERIOUS,
        Skill::CureCritic => &CURE_CRITIC,
        Skill::Heal => &HEAL,
        _ => return None,
    })
}

/// What somebody can have of everything, and how they are.
fn body_of(stage: &impl Magic, who: CharacterId) -> Option<Body> {
    body(stage, who, stage.now())
}

fn hit_points(stage: &impl Magic, who: CharacterId) -> i32 {
    let one = stage.world().character(who);
    one.map_or(0, |one| one.life().hit_points())
}

/// Nobody hurts themselves by healing, nor another player, whatever they are.
fn is_hurt_by_it(world: &World, caster: CharacterId, target: CharacterId) -> bool {
    let is_played = world.player_in(target).is_some();
    let is_a_player = world.character(target).is_some_and(|one| {
        let is_a_shape = one.traits().flags.has(MonsterFlags::POLYSELF);
        one.is_player() || is_a_shape
    });
    caster != target && is_undead(world, target) && !is_a_player && !is_played
}

/// `spell_cure_light`, `spell_cure_serious`, `spell_cure_critic` and `spell_heal`.
pub(super) fn carry_out(
    stage: &mut impl Magic,
    working: Working,
    target: CharacterId,
    heals: &Heals,
) {
    let Working { caster, level, .. } = working;
    for spell in heals.cures {
        also(stage, working, *spell, target);
    }
    let classes = classes_of(stage.world(), caster);
    let is_cleric = classes.set.has(Class::Cleric);
    // The server asks what lets it out only for the one that cures besides.
    let is_strong = working.source == Source::Potion && !heals.cures.is_empty();
    let counts = match (is_strong, is_cleric) {
        (true, _) => Some(level),
        (false, true) => Some(classes.levels.of(Class::Cleric)),
        (false, false) => None,
    };
    let points = heals.points(counts, stage.random());
    if is_hurt_by_it(stage.world(), caster, target) {
        return hurt(stage, caster, target, points * HURTS);
    }
    let Some(most) = body_of(stage, target).map(|body| body.most_hit_points()) else {
        return;
    };
    let healed = stage.world_mut().heal(target, points, most);
    reads(stage, target, heals.own);
    show(stage, heals.around, target, true);
    if is_cleric {
        learning::by_healing(stage, caster, healed.saturating_mul(heals.worth));
    }
}

fn hurt(stage: &mut impl Magic, caster: CharacterId, target: CharacterId, points: i32) {
    let world = stage.world();
    let room = world.room_of(target).and_then(|room| world.room(room));
    if room.is_some_and(|room| room.flags.has(RoomFlags::PEACEFUL)) {
        let own = "Your heal spell has no effect in this room.\n\r";
        reads(stage, caster, own);
        let around = "The heal spell quickly dissipates upon touching $n's undead flesh.\n\r";
        return show(stage, around, target, true);
    }
    reads(stage, target, "Pain rushes through your undead body!\n\r");
    show(stage, "$n is hurt by healing forces!", target, true);
    let _: Fate = stage.hurt(caster, target, points, Means::Skill(Skill::Heal));
}

/// `spell_refresh`
pub(super) fn refresh(stage: &mut impl Magic, level: u8, target: CharacterId) {
    let gain = 50 * u32::from(level / 10).max(1);
    if let Some(most) = body_of(stage, target).map(|body| body.most_movement()) {
        stage.world_mut().movement_comes_back(target, gain, most);
    }
    reads(stage, target, "You feel refreshed.\n\r");
    show(stage, "$n feels refreshed.", target, true);
}

/// `spell_mana`. What the caster gives up for it is only the price of the spell.
pub(super) fn give_mana(stage: &mut impl Magic, caster: CharacterId, target: CharacterId) {
    if let Some(most) = body_of(stage, target).map(|body| body.most_mana()) {
        stage.world_mut().mana_comes_back(target, 50, most);
    }
    // As others read them, and not the words by which they find a monster.
    let name = |who| {
        let one = stage.world().character(who);
        one.map_or(Vec::new(), |one| {
            one.about().short_description.as_bytes().to_vec()
        })
    };
    let (from, to) = (name(caster), name(target));
    let theirs = b" restores some of your arcane powers.\n\r";
    stage.tell(target, &[from.as_slice(), theirs].concat());
    let own = b"You sacrifice some of your mana to restore ";
    stage.tell(caster, &[own, to.as_slice(), b"'s\r\n"].concat());
}

/// `spell_empathic_heal`: the caster takes the wounds of somebody, and falls down if they have few
/// hit points left.
pub(super) fn take_wounds(stage: &mut impl Magic, working: Working, target: CharacterId) {
    let caster = working.caster;
    let can_give = hit_points(stage, caster) - 1;
    if can_give < 10 {
        let text = "You cannot possibly assist in your condition!\n\r";
        return reads(stage, caster, text);
    }
    let Some(most) = body_of(stage, target).map(|body| body.most_hit_points()) else {
        return;
    };
    reads(stage, target, "Healing power courses through you.\n\r");
    let to = |text| Act::new(text, caster).towards(target);
    stage.act(&to("$n uses empathic heal on $N.").hidden(), To::Room);
    stage.act(&to("You use empathic healing to aid $N."), To::Actor);
    let gives = stage.world_mut().heal(target, can_give, most);
    for spell in [Skill::CureBlind, Skill::RemovePoison] {
        also(stage, working, spell, target);
    }
    if !is_god(stage, caster) {
        let lies = Coded::from(Position::Stunned);
        let own = stage.world().character(caster);
        let lay_there = own.is_some_and(|own| own.life().position() == lies);
        let death = stage.world_mut().hurt(caster, gives);
        debug_assert!(death.is_none(), "they keep one hit point");
        if lay_there {
            // For the one before, out of the same staff. This gets nobody up.
            stage.world_mut().stun(caster);
        }
        if hit_points(stage, caster) < 200 {
            let own = "You collapse from the great physical and mental effort of healing.";
            let around = "$n collapses from the great physical and mental effort of healing.";
            show_actor(stage, own, caster);
            show(stage, around, caster, true);
            stage.world_mut().holds_back(caster, 6 * ROUND);
            stage.world_mut().stun(caster);
        }
    }
    let own_most = body_of(stage, caster).map_or(1, |body| body.most_hit_points());
    let part = f64::from(gives as f32 / own_most as f32);
    stage.world_mut().leans(caster, (25.0 * part) as i32);
}

/// `spell_heroes_feast`
pub(super) fn feast(stage: &mut impl Magic, working: Working) {
    let caster = working.caster;
    let mut there = People::around(stage, caster);
    while let Some(who) = there.next(stage) {
        let own = stage.world().character(caster);
        let is_awake = own.is_some_and(|own| own.life().position().is_above(Position::Sleeping));
        if !stage.world().are_grouped(who, caster) || !is_awake {
            continue;
        }
        for condition in [Condition::Full, Condition::Quenched] {
            // Whoever had nothing left still reads nothing: they have more now.
            let _ = stage.world_mut().gain_condition(who, condition, 24);
        }
        let Some(can) = body_of(stage, who) else {
            continue;
        };
        if hit_points(stage, who) < can.most_hit_points() {
            also(stage, working, Skill::CureLight, who);
        }
        if !there.has(stage, who) {
            // It hurts the undead, who run from it or die.
            continue;
        }
        let one = stage.world().character(who);
        if one.is_some_and(|one| one.energy().movement() < can.most_movement()) {
            also(stage, working, Skill::Refresh, who);
        }
        reads(stage, who, "You partake of a magnificent feast!\n\r");
    }
}

/// Whether they have just as many hit points as they can have, without what their age gives them.
pub(super) fn is_unhurt(stage: &impl Magic, who: CharacterId) -> bool {
    let most = stage.world().numbers_of(who).map(|own| own.most_hit_points);
    most == Some(hit_points(stage, who))
}

/// Somebody gets so many hit points back, up to what they can have.
pub(super) fn heal(stage: &mut impl Magic, who: CharacterId, points: i32) {
    if let Some(body) = body_of(stage, who) {
        stage.world_mut().heal(who, points, body.most_hit_points());
    }
}

/// `do_drain_mana`: the caster gets half of the mana that this takes from somebody, the more the higher both
/// are. How well the caster knows it is only drawn if it can do anything to that one. Whether it took any.
pub(super) fn takes_mana(stage: &mut impl Magic, working: Working, from: CharacterId) -> bool {
    let Working { caster, spell, .. } = working;
    let levels = [caster, from].map(|who| i32::from(level_of(stage.world(), who)));
    let strength = stage.random().dice(2, levels.iter().sum());
    let flags = stage.world().flags_of(from).unwrap_or_default();
    let known = stage.world().skill_of(caster, spell).unwrap_or(0);
    let strength = drain_strength(strength, flags.immunity, known, || {
        stage.random().number(1, 101)
    });
    let most = body_of(stage, caster).map_or(0, |body| body.most_mana());
    let taken = (stage.world_mut()).drain_mana(caster, from, strength, most);
    taken > 0
}

/// Immunity spares the draw, resistance halves what a successful roll would have taken.
fn drain_strength(points: i32, against: Immunity, known: u8, roll: impl FnOnce() -> i32) -> i32 {
    if against.immune.has(Immunities::DRAIN) || i32::from(known) < roll() {
        0
    } else if against.resistant.has(Immunities::DRAIN) {
        points / 2
    } else {
        points
    }
}

fn touches(own_level: u8, source: Source) -> (u8, Saving) {
    match source {
        Source::Wand => (1, Saving::Rod),
        _ => (super::harm::strikes(own_level, 40, 3), Saving::Spell),
    }
}

/// `spell_vampyric_touch`: half of what it takes from somebody goes to the caster.
pub(super) fn drain(stage: &mut impl Magic, working: Working, target: CharacterId) {
    let Working { caster, level, .. } = working;
    turns_on(stage, target, caster);
    let own_level = level_of(stage.world(), caster);
    let (blows, saving) = touches(own_level, working.source);
    let sides = match classes_of(stage.world(), caster).is_pure() {
        true => 14,
        false => 10,
    };
    for _ in 0..blows {
        let points = stage.random().dice(level.into(), sides);
        let points = match saves(stage, target, saving, -2) {
            true => points / 2,
            false => points,
        };
        let before = hit_points(stage, target);
        let fate = stage.hurt(caster, target, points, Means::Skill(Skill::VampyricTouch));
        let after = match fate {
            Fate::Lives => hit_points(stage, target),
            Fate::Died => 0,
        };
        let gain = (before - after) / 2;
        if gain <= 0 {
            return;
        }
        stage.world_mut().leans(caster, -20);
        if let Some(most) = body_of(stage, caster).map(|body| body.most_hit_points()) {
            stage.world_mut().heal(caster, gain, most);
        }
        if fate == Fate::Died || has_gone(stage, caster) {
            return;
        }
    }
}

/// `spell_blessing`, which only a potion has. The server means to give less by it than a paladin
/// does, and gives everything up to 34 to whoever drinks it: see "A potion of blessing" in
/// compat/README.md.
pub(super) fn bless(stage: &mut impl Magic, working: Working) {
    let Working {
        caster,
        level,
        source,
        ..
    } = working;
    if source != Source::Potion {
        let text =
            "A paladins blessing was cast as a spell, this is a serious bug - fix immediately";
        return all_gods_read(stage, &text);
    }
    let one = stage.world().character(caster);
    let alignment = one.map_or(0, |one| one.traits().alignment);
    let factor = match alignment {
        ..0 => -1,
        0..350 => 0,
        350 => 1,
        1000 => 3,
        _ => 2,
    };
    let rating = i64::from(level) * i64::from(alignment) / 1000 + 2 * factor;
    let rating = (rating - 35).max(34);

    let working = Working {
        source: Source::Spell,
        ..working
    };
    bestow(stage, working, caster, rating);
    show(stage, "$n has just been blessed by the gods!", caster, true);
    let own = Act::new("You have been truly blessed!", caster);
    stage.act(&own.hidden(), To::Actor);
    stage.world_mut().holds_back(caster, ROUND);
}

/// A paladin's alignment and level count together. A party adds at most three points.
pub(super) fn blessing(level: u8, alignment: i32, own: bool, theirs: i32, others: usize) -> i64 {
    i64::from(level) * i64::from(alignment) / 1000
        + i64::from(own)
        + i64::from(theirs > 350)
        + i64::from(theirs == 1000)
        + others.min(3) as i64
}

/// What a blessing gives, whether from a potion or a paladin.
#[derive(Clone, Copy)]
enum Blessing {
    Ward(Skill),
    Spell(Skill),
    Food,
    HolyPower,
}

/// Each gift has its own minimum. Once either person is gone, even the final
/// message and the food must be left out.
fn gifts(rating: i64, mut give: impl FnMut(Blessing) -> bool) {
    use Blessing::*;
    for (least, gift) in [
        (1, Ward(Skill::Bless)),
        (2, Ward(Skill::Armor)),
        (5, Ward(Skill::Strength)),
        (7, Spell(Skill::Refresh)),
        (10, Ward(Skill::SenseLife)),
        (15, Ward(Skill::TrueSight)),
        (20, Spell(Skill::CureCritic)),
        (25, Ward(Skill::Sanctuary)),
        (30, Spell(Skill::Heal)),
        (35, Spell(Skill::RemovePoison)),
        (35, Spell(Skill::RemoveParalysis)),
        (40, Spell(Skill::Heal)),
        (45, Food),
        (55, Spell(Skill::Heal)),
        (55, HolyPower),
    ] {
        if rating < least || !give(gift) {
            break;
        }
    }
}

pub(super) fn bestow(stage: &mut impl Magic, working: Working, target: CharacterId, rating: i64) {
    gifts(rating, |gift| {
        match gift {
            Blessing::Ward(spell) if is_under(stage.world(), target, spell) => return true,
            Blessing::Ward(spell) | Blessing::Spell(spell) => also(stage, working, spell, target),
            Blessing::Food => {
                for condition in [Condition::Quenched, Condition::Full] {
                    if let Some(person) = stage.world().character(target) {
                        let by = 24 - i32::from(person.conditions().of(condition));
                        let _ = stage.world_mut().gain_condition(target, condition, by);
                    }
                }
            }
            Blessing::HolyPower => reads(
                stage,
                target,
                "An awesome feeling of holy power overcomes you!\n\r",
            ),
        }
        // A cure can kill an undead monster or, through it, the caster.
        !has_gone(stage, target) && !has_gone(stage, working.caster)
    });
}

#[cfg(kani)]
mod proofs {
    use super::{CURE_CRITIC, CURE_LIGHT, CURE_SERIOUS, HEAL, HURTS, Heals};
    use crate::random::Random;

    use super::{Immunities, Immunity, drain_strength};

    /// From the two dice to the request that `World::drain_mana` caps by what is there.
    fn check_drain(early: bool) {
        let flags = Immunity {
            resistant: Immunities(kani::any()),
            immune: Immunities(kani::any()),
            susceptible: Immunities(kani::any()),
        };
        let known: u8 = kani::any();
        let points = i32::from(kani::any::<u16>());
        let roll = kani::any_where::<i32, _>(|roll| (1..=101).contains(roll));
        let mut draws = 0;
        let mut draw = || {
            draws += 1;
            roll
        };
        let request = if early {
            let rolled = draw();
            drain_strength(points, flags, known, || rolled)
        } else {
            drain_strength(points, flags, known, draw)
        };
        let immune = flags.immune.has(Immunities::DRAIN);
        let resists = flags.resistant.has(Immunities::DRAIN);
        let succeeds = roll <= i32::from(known) && !immune;
        kani::cover!(immune && resists);
        kani::cover!(succeeds && roll == i32::from(known) && resists && points % 2 == 1);
        assert_eq!(draws, i32::from(!immune));
        let full = if succeeds { points } else { 0 };
        assert_eq!(request, full >> u32::from(resists));
    }

    #[kani::proof]
    fn only_immunity_spares_the_roll() {
        check_drain(false);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn rolling_before_immunity_is_noticed() {
        check_drain(true);
    }

    const ALL: [&Heals; 4] = [&CURE_LIGHT, &CURE_SERIOUS, &CURE_CRITIC, &HEAL];

    /// What counts above the paladin's own merit, for every alignment a save can have.
    #[kani::proof]
    fn only_three_companions_count() {
        let level: u8 = kani::any();
        let own: bool = kani::any();
        let alignment: i32 = kani::any_where(|a| *a >= 350);
        let theirs: i32 = kani::any_where(|a| *a >= 0);
        let companions: usize = kani::any();
        let rating = super::blessing(level, alignment, own, theirs, companions);
        let base = i64::from(level) * i64::from(alignment) / 1000;
        let merit = match theirs {
            0..=350 => 0,
            1_000 => 2,
            _ => 1,
        };
        let company = if companions >= 3 {
            3
        } else {
            companions as i64
        };
        assert_eq!(rating, base + i64::from(own) + merit + company);
        assert!(rating >= 0);
        assert!(rating > 0 || level <= 2 && !own && companions == 0 && theirs <= 350);
        kani::cover!(rating == 0);
        kani::cover!(rating > 54 && companions > 3);
    }

    /// Every possible strength and every point where a gift ends the blessing.
    #[kani::proof]
    #[kani::unwind(17)]
    fn a_blessing_goes_only_as_far_as_it_can() {
        use super::{Blessing::*, Skill, gifts};
        let rating: i64 = kani::any();
        let ends: u8 = kani::any_where(|n| *n > 0);
        let offered = match rating {
            ..=0 => 0,
            1 => 1,
            2..=4 => 2,
            5..=6 => 3,
            7..=9 => 4,
            10..=14 => 5,
            15..=19 => 6,
            20..=24 => 7,
            25..=29 => 8,
            30..=34 => 9,
            35..=39 => 11,
            40..=44 => 12,
            45..=54 => 13,
            _ => 15,
        };
        let mut count = 0u8;
        gifts(rating, |gift| {
            count += 1;
            assert!(count <= ends && count <= offered);
            assert!(matches!(
                (count, gift),
                (1, Ward(Skill::Bless))
                    | (2, Ward(Skill::Armor))
                    | (3, Ward(Skill::Strength))
                    | (4, Spell(Skill::Refresh))
                    | (5, Ward(Skill::SenseLife))
                    | (6, Ward(Skill::TrueSight))
                    | (7, Spell(Skill::CureCritic))
                    | (8, Ward(Skill::Sanctuary))
                    | (9 | 12 | 14, Spell(Skill::Heal))
                    | (10, Spell(Skill::RemovePoison))
                    | (11, Spell(Skill::RemoveParalysis))
                    | (13, Food)
                    | (15, HolyPower)
            ));
            count != ends
        });
        assert!(count == offered.min(ends));
        kani::cover!(offered == 15 && count == 7);
        kani::cover!(offered == 15 && count == 14);
        kani::cover!(count == 15);
    }

    /// Any sum that these dice can have, without throwing each of them.
    struct Any;

    impl Random for Any {
        fn number(&mut self, low: i32, high: i32) -> i32 {
            kani::any_where(|number| (low..=high).contains(number))
        }

        fn number_range(&mut self, low: i32, high: i32) -> i32 {
            self.number(low, high)
        }

        fn dice(&mut self, count: i32, sides: i32) -> i32 {
            self.number(count, count * sides)
        }
    }

    /// The caster's level decides the greatest number of touches.
    /// The last mortal level gets one extra. A higher level does not.
    #[kani::proof]
    fn how_often_vampyric_touch_can_strike() {
        use super::{Saving, Source};
        let level: u8 = kani::any();
        let pick: usize = kani::any();
        kani::assume(pick < Source::ALL.len());
        let source = Source::ALL[pick];
        let (attempts, saving) = super::touches(level, source);
        if source == Source::Wand {
            assert!(attempts == 1 && saving == Saving::Rod);
        } else {
            assert!(saving == Saving::Spell);
            let want = match level {
                0..=79 => 1,
                80..=119 => 2,
                125 => 4,
                _ => 3,
            };
            assert!(attempts == want);
        }
        kani::cover!(
            source == Source::Spell && level == 40 && attempts == 1,
            "the crimson death"
        );
        kani::cover!(
            source == Source::Wand && level == 125 && attempts == 1,
            "a wand"
        );
        kani::cover!(attempts == 4, "an extra touch");
        kani::cover!(level > 125 && attempts == 3, "above all mortals");
    }

    /// Whoever heals, at any level and with any luck: it heals something, a cleric no less than
    /// their spell promises, and what the undead lose by it and what it is worth are numbers.
    #[kani::proof]
    fn every_healing_is_a_number() {
        let heals = ALL[kani::any_where::<usize, _>(|place| *place < ALL.len())];
        let level: Option<u8> = kani::any();
        let points = heals.points(level, &mut Any);
        assert!(points > 0);
        assert!(level.is_none() || points >= heals.least);
        assert!(points.checked_mul(HURTS).is_some());
        assert!(points.checked_mul(heals.worth).is_some());
        kani::cover!(level.is_some() && points == heals.least);
        kani::cover!(level.is_some() && points > heals.least);
        kani::cover!(level.is_none());
    }
}
