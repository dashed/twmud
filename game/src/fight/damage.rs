//! Somebody is hurt: `damage` and `MissileDamage` in fight.c.

use crate::channels::log::all_gods_read;
use std::ops::RangeInclusive;

use rules::blows::{Feels, Harm, Landing, Target, Wards, With, arrives, left_of};
use rules::flags::{AffectFlags, MoreAffectFlags};
use rules::position::Position;

use super::death::is_taken_to;
use super::killed::killed;
use super::words::{MISSES, Said, of_a_hit};
use super::{Fate, Means, Scene, Strike, begin, shields, shown, stop};
use crate::effects::change::On;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::riding;
use crate::sight::is_immortal;
use crate::skills::{Aura, Skill};
use crate::slot::Slot;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::{ItemFlags, MonsterFlags, PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, Death, Gone, Here, ItemId, Team, World};
use crate::world::number::RoomNumber;
use crate::world::template::WithCodes;

const TO_GET_UP: u32 = 2 * ROUND;

/// Whoever has more attackers than this has no hand free for one more.
const MOST_TO_FIGHT_BACK: usize = 5;

/// The rooms in which teams capture flags.
const FIELD: RangeInclusive<i64> = 33300..=33398;

/// Somebody hurts somebody by so many points, before anything protects from it. They fight each other
/// from then on. If it was their end, that is seen to when this comes back.
///
/// Less than 0 is no damage at all, and nobody notices. 0 is a miss.
pub fn damage(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    points: i32,
    with: Means,
) -> Fate {
    hurts(scene, by, who, points, with, Way::ByHand)
}

/// The same from afar, for what is shot or thrown: only whoever is struck begins to fight.
pub fn shot(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    points: i32,
    with: Means,
) -> Fate {
    hurts(scene, by, who, points, with, Way::FromAfar)
}

/// Somebody hurts themselves by what they do to others, and may die of it: `hurt_oneself`. Whatever
/// protects them helps.
pub fn hurts_oneself(scene: &mut impl Scene, who: CharacterId, points: i32, with: Means) {
    let left = arrives_at(scene, who, who, points, with);
    let death = scene.world_mut().hurt(who, left);
    // Nothing comes after it, whether they live or not.
    let _: Fate = comes_of(scene, who, who, death);
}

/// The evil eye has already taken its hit points. Only the end of the wound is left.
pub trait Cursed: Stage {
    fn after_the_eye(&mut self, by: CharacterId, who: CharacterId, death: Option<Death>);
}

impl<S: Scene> Cursed for S {
    fn after_the_eye(&mut self, by: CharacterId, who: CharacterId, death: Option<Death>) {
        let _: Fate = comes_of(self, by, who, death);
    }
}

/// What comes of a wound, whichever way somebody has got it, when all have read of it: the dead die, and
/// whoever lies there fights nobody any more. `DamageEpilog`.
fn comes_of(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    death: Option<Death>,
) -> Fate {
    if let Some(death) = death {
        killed(scene, death, by);
        return Fate::Died;
    }
    // Whoever is badly hurt may have fled as they read of it, and what they ran into may have been the
    // end of them or of whoever struck them. Then the blow is over.
    let world = scene.world();
    if world.character(who).is_none() {
        return Fate::Died;
    }
    let is_out = !world.is_awake(who) && world.opponent(who).is_some();
    if is_out && world.character(by).is_some() {
        stop(scene, who);
    }
    Fate::Lives
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    ByHand,
    /// It never lands better than usual, and whoever sent it does not begin to fight.
    FromAfar,
}

fn hurts(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    points: i32,
    with: Means,
    way: Way,
) -> Fate {
    let room = match may_hurt(scene, by, who, with) {
        Ok(room) => room,
        Err(fate) => return fate,
    };
    let world = scene.world();
    if flag_protects(way, room, || [world.team_of(by), world.team_of(who)]) {
        return Fate::Lives;
    }
    let Some(points) = of_mortals(world, who, points).filter(|points| *points >= 0) else {
        return Fate::Lives;
    };
    if by == who || !reaches(with) && world.room_of(by) != world.room_of(who) {
        return Fate::Lives;
    }
    if world.mount(by) == Some(who) {
        riding::falls_off(scene, by);
    }

    let left = arrives_at(scene, by, who, points, with);
    let blow = match way {
        Way::ByHand => lands(scene, by, who, left, with),
        Way::FromAfar => left,
    };
    let all = shields::act(scene, by, who, blow);
    let flags = scene.world().flags_of(by);
    let despairs = flags.is_some_and(|flags| flags.more.has(MoreAffectFlags::DESPAIR));
    let all = if despairs { all / 2 } else { all };
    let death = scene.world_mut().hurt(who, all);

    // What is read is the blow alone. Each shield has said for itself what it does, and nobody reads
    // that whoever strikes despairs.
    tell_of(scene, by, who, blow, with, death.is_some());
    if death.is_some() {
        let text = "$CGYou are dead!$CN  Sorry...";
        scene.act(&Act::new(text, who).felt(), To::Actor);
    } else {
        tell_how_they_are(scene, who, blow);
    }
    let fate = comes_of(scene, by, who, death);
    if fate == Fate::Died || scene.world().character(by).is_none() {
        return fate;
    }
    if way == Way::FromAfar || with != Means::Strike(Strike::Impale) {
        strikes_back(scene, who, by);
    }
    if way == Way::ByHand && with != Means::Strike(Strike::Impale) {
        joins(scene, by, who);
    }
    Fate::Lives
}

/// On the flag field, even a shared negative team stops ordinary damage.
/// MissileDamage skips this rule. A duel has its own test in World::may_attack.
fn flag_protects(
    way: Way,
    room: Option<RoomNumber>,
    teams: impl FnOnce() -> [Option<Team>; 2],
) -> bool {
    if way == Way::FromAfar || !room.is_some_and(|room| FIELD.contains(&room.0)) {
        return false;
    }
    let [one, other] = teams();
    one.is_some() && one == other
}

/// Whether anybody can be hurt here at all. On success, keep the attacker's
/// room number for the flag rule.
fn may_hurt(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    with: Means,
) -> Result<Option<RoomNumber>, Fate> {
    let world = scene.world();
    let Some(struck) = world.character(who) else {
        return Err(Fate::Died);
    };
    if world.character(by).is_none() {
        return Err(Fate::Lives);
    }
    if struck.life().lies_dead() {
        let mut text = b"DamCheckDeny called for dead victim: ".to_vec();
        text.extend(name_of(world, who));
        all_gods_read(scene, &text);
        return Err(Fate::Died);
    }
    let room = world.room_of(by).and_then(|room| world.room(room));
    let is_let = matches!(with, Means::Skill(Skill::Poison | Skill::Pulse));
    if let Some(room) = room.filter(|room| room.flags.has(RoomFlags::PEACEFUL) && !is_let) {
        let (what, number) = (with.number(), room.number().0);
        let text = format!("damage(,,,{what}) called in PEACEFUL room, room number = {number}");
        all_gods_read(scene, &text);
        return Err(Fate::Lives);
    }
    Ok(room.map(|room| room.number()))
}

/// Nothing hurts a god, but everybody sees that it misses. Nobody even notices for some monsters:
/// none. `SkipImmortals`.
fn of_mortals(world: &World, who: CharacterId, points: i32) -> Option<i32> {
    let is = world.character(who)?;
    if is.traits().flags.has(MonsterFlags::IMMORTAL) {
        return None;
    }
    let is_god = is.player().is_some() && is_immortal(is, &world.rank(who));
    Some(if is_god { 0 } else { points })
}

fn target(world: &World, who: CharacterId) -> Option<Target> {
    let is = world.character(who)?;
    let flags = world.flags_of(who)?;
    let wards = Wards {
        sanctuary: flags.affected.has(AffectFlags::SANCTUARY),
        tolerance: flags.more.has(MoreAffectFlags::TOLERANCE),
    };
    let room = world.room_of(who).and_then(|room| world.room(room));
    Some(Target {
        wards,
        is_player: is.is_player(),
        under_water: room.is_some_and(|room| room.sector == Sector::Underwater.into()),
        immunity: flags.immunity,
    })
}

/// What reaches a victim of a trap, before the saving throw. Sanctuary
/// halves it even for a player. Nobody struck a blow here.
pub(crate) fn from_trap(world: &World, who: CharacterId, kind: i32, level: i32) -> Option<i32> {
    let base = if kind < 0 { 0 } else { level.saturating_mul(3) };
    let points = of_mortals(world, who, base)?;
    let to = target(world, who)?;
    let points = if to.wards.sanctuary {
        (points / 2).max(0)
    } else {
        points
    };
    Some(arrives(
        points,
        Harm::of(kind),
        to.under_water,
        &to.immunity,
    ))
}

/// What hurts somebody in another room, too.
fn reaches(with: Means) -> bool {
    matches!(
        with,
        Means::Strike(Strike::Impale) | Means::Skill(Skill::Pulse)
    )
}

/// An aura checks the target before choosing its words. In a fight this already has effects,
/// including wear on equipment and a check for a rider. It does not take hit points.
pub trait FeelsAura: Stage {
    fn feels_aura(&mut self, by: CharacterId, who: CharacterId, points: i32, aura: Aura) -> bool;
}

impl<S: Scene> FeelsAura for S {
    fn feels_aura(&mut self, by: CharacterId, who: CharacterId, points: i32, aura: Aura) -> bool {
        arrives_at(self, by, who, points, Means::Aura(aura)) > 0
    }
}

/// What is left of it when it gets to them: `DamageTrivia`.
pub(super) fn arrives_at(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    points: i32,
    with: Means,
) -> i32 {
    if scene.world().leader(who) == Some(by) {
        scene.stops_following(who);
    }
    shows_up(scene, by);

    let world = scene.world();
    let Some(to) = target(world, who) else {
        return 0;
    };

    let most = scene.most(by);
    let striker = world.character(by);
    let movement = striker.map_or(0, |is| is.energy().movement());
    let hit_points = striker.map_or(0, |is| is.life().hit_points());
    let feels = Feels::of(movement, most.movement.into(), hit_points, most.hit_points);
    let left = left_of(
        points,
        feels,
        with.number(),
        strikes_with(world, by, with),
        &to,
    );
    if feels.exhausted && scene.random().number(1, 2) == 2 {
        scene.tell(by, "You're exhausted!  You dont hit as hard.\n\r");
    }
    if feels.desperate && scene.random().number(1, 2) == 2 {
        scene.tell(by, "LOW HIT POINTS!!  You fight HARDER!\n\r");
    }

    scene.wears(who, with, left);
    let left = left.max(0);

    let world = scene.world();
    let hit_points = (world.character(who)).map_or(0, |is| is.life().hit_points());
    let flags = world.flags_of(who);
    let is_saved = flags.is_some_and(|flags| flags.affected.has(AffectFlags::LIFE_PROT));
    let kills = with.number() != Means::Skill(Skill::Poison).number();
    if is_saved && kills && hit_points.saturating_sub(left) < 1 {
        saves_their_life(scene, who);
        return 0;
    }
    rocks(scene, who, left);
    left
}

/// Whoever strikes is seen, and does not sneak any more: `appear`.
fn shows_up(scene: &mut impl Scene, by: CharacterId) {
    if is_affected(scene.world(), by, AffectFlags::INVISIBLE) {
        let act = Act::new("$n suddenly fades into existence.", by);
        scene.act(&act, To::Room);
        if let Some(mut effects) = scene.world_mut().effects_mut(by) {
            effects.appear();
        }
    }
    if is_affected(scene.world(), by, AffectFlags::SNEAK)
        && let Some(mut effects) = scene.world_mut().effects_mut(by)
    {
        effects.end_all_of(Skill::Sneak.number() as i16);
    }
}

pub(super) fn is_affected(world: &World, who: CharacterId, flag: AffectFlags) -> bool {
    let flags = world.flags_of(who);
    flags.is_some_and(|flags| flags.affected.has(flag))
}

/// What a skin asks of a blow: `WeaponCheck`.
fn strikes_with(world: &World, by: CharacterId, with: Means) -> With {
    let Means::Strike(strike) = with else {
        return With::Magic;
    };
    let Some(is) = world.character(by) else {
        return With::Hands;
    };
    if is.player().is_none() {
        return With::Nature {
            level: is.life().level(),
        };
    }
    let weapon = world.worn(by, Slot::Wielded);
    match weapon.and_then(|weapon| world.item(weapon)) {
        Some(weapon) if strike != Strike::Hit => {
            let effects = weapon.effects.iter();
            let better = effects.filter(|it| it.is_on(On::HitBonus) || it.is_on(On::HitAndDamage));
            let hit_bonus = better.fold(0, |sum: i32, it| sum.wrapping_add(it.by as i32));
            With::Weapon { hit_bonus }
        }
        _ => With::Hands,
    }
}

/// What would have been the end of them breaks a thing that they have on, and brings them home:
/// `BreakLifeSaverObj`. Nobody asks whether they may be in that room, on purpose: who could not go
/// home would die.
fn saves_their_life(scene: &mut impl Scene, who: CharacterId) {
    let world = scene.world();
    let saves = |item: ItemId| {
        let effects = world.item(item).map(|item| &item.effects);
        effects.is_some_and(|effects| {
            let flags = effects.iter().filter(|it| it.is_on(On::Affected));
            let mut flags = flags.map(|it| AffectFlags(it.by.cast_unsigned()));
            flags.any(|flags| flags.has(AffectFlags::LIFE_PROT))
        })
    };
    let worn = Slot::ALL.iter().rev();
    let Some(saver) = worn
        .filter_map(|slot| world.worn(who, *slot))
        .find(|item| saves(*item))
    else {
        let mut text = name_of(world, who);
        text.extend(b" has AFF_LIFE_PROT but no life saver");
        return all_gods_read(scene, &text);
    };
    let act = |text| Act::new(text, who).with(saver).towards(who).hidden();
    let room = "$N disappears as $p shatters with a blinding flash of light!";
    scene.act(&act(room), To::Room);
    let mine = "Your world shifts as $p shatters with a blinding flash of light!";
    scene.act(&act(mine), To::Actor);
    scene.breaks(who, saver);

    let world = scene.world();
    if world.character(who).is_none() {
        return;
    }
    let home = world.home_of(who).unwrap_or(RoomNumber::PORTAL);
    if world.find_room(home).is_none() {
        let mut text = b"Recalling ".to_vec();
        text.extend(name_of(world, who));
        text.extend(format!(" to non-exist room {}\n\r", home.0).as_bytes());
        all_gods_read(scene, &text);
    }
    is_taken_to(scene, who, home);
    let act = Act::new("$n appears in the middle of the room.", who);
    scene.act(&act.hidden(), To::Room);
    scene.looks(who);
}

/// `GET_NAME`: what others read, also of a monster.
pub(crate) fn name_of(world: &World, who: CharacterId) -> Vec<u8> {
    let is = world.character(who);
    is.map_or(Vec::new(), |is| {
        is.about().short_description.as_bytes().to_vec()
    })
}

/// A blow may throw a rider off, whether it is for them or for their mount.
fn rocks(scene: &mut impl Scene, who: CharacterId, left: i32) {
    let world = scene.world();
    let (rider, by) = match (world.mount(who), world.rider(who)) {
        (Some(_), _) => (who, -(left / 2)),
        (None, Some(rider)) => (rider, left.wrapping_neg()),
        (None, None) => return,
    };
    if !riding::stays_on(scene, rider, by) {
        riding::falls_off(scene, rider);
        scene.world_mut().holds_back(rider, TO_GET_UP);
    }
}

/// Some blows do more than others, and that is read: `CriticalDamage`.
fn lands(scene: &mut impl Scene, by: CharacterId, who: CharacterId, left: i32, with: Means) -> i32 {
    let landing = Landing::drawn(scene.random().number(1, 60), left);
    if with == Means::Skill(Skill::Pulse) {
        return left;
    }
    let said = match landing {
        Landing::Plain => return left,
        Landing::Severe => Said {
            actor: "$CRYou severely wound $N doing double damage!$CN",
            other: "$Cr$n severely wounds you doing double damage!$CN",
            room: "$n $CRdevastates$CN $N with a double damage attack!",
        },
        Landing::Critical => Said {
            actor: "You $CRcritically$CN hit $N!",
            other: "$n $CRcritically$CN hits you!",
            room: "$n strikes $N with a $CRcritical$CN hit!",
        },
    };
    let act = |text| Act::new(text, by).towards(who);
    scene.act(&act(said.other), To::Other);
    scene.act(&act(said.room).hidden(), To::Room);
    scene.act(&act(said.actor), To::Actor);
    landing.damage(left)
}

/// They read of a blow that does so much, and it hurts nobody: `DamageMessages`. Whoever is struck may
/// run away as they read it, and may leave the game on the way.
pub fn shows(scene: &mut impl Scene, by: CharacterId, who: CharacterId, blow: i32, with: Means) {
    tell_of(scene, by, who, blow, with, false);
    tell_how_they_are(scene, who, blow);
}

/// What they read of the blow itself.
fn tell_of(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    blow: i32,
    with: Means,
    is_dead: bool,
) {
    let weapon = scene.world().worn(by, Slot::Wielded);
    let act = |text: Phrase| {
        let act = Act::new(text, by).towards(who);
        match weapon {
            Some(weapon) => act.with(weapon),
            None => act,
        }
    };
    if let Means::Strike(strike) = with {
        let said = match blow {
            0 => MISSES[scene.random().number(0, MISSES.len() as i32 - 1) as usize],
            _ => of_a_hit(blow),
        };
        scene.act(&act(with_words(said.room, strike)), To::Room);
        let mine = shown(scene.world(), by, with_words(said.actor, strike), blow);
        scene.act(&act(mine), To::Actor);
        let theirs = shown(scene.world(), by, with_words(said.other, strike), blow);
        scene.act(&act(theirs).felt(), To::Other);
        if weapon.is_some() && blow > 0 {
            breaks_what_is_brittle(scene, by);
        }
        return;
    }

    let world = scene.world();
    let is = world.character(who);
    let is_god =
        is.is_some_and(|is| is.player().is_some() && is_immortal(is, &scene.world().rank(who)));
    let texts = scene.texts().iter();
    let fitting = texts.filter(|text| text.attack == with.number());
    let fitting = fitting.map(|text| match blow {
        _ if is_god => &text.at_a_god,
        0 => &text.misses,
        _ if is_dead => &text.kills,
        _ => &text.hits,
    });
    let fitting: Vec<_> = fitting.cloned().collect();
    for deed in fitting {
        // Of each kind there is one text. The server draws among them all the same.
        scene.random().dice(1, 1);
        let read = |text: &WithCodes| Phrase::from(text);
        let mine = shown(scene.world(), by, read(&deed.actor), blow);
        scene.act(&act(mine), To::Actor);
        let theirs = shown(scene.world(), by, read(&deed.other), blow);
        scene.act(&act(theirs).felt(), To::Other);
        scene.act(&act(read(&deed.room)), To::Room);
    }
}

/// The text with the words for how somebody strikes: `replace_string`.
fn with_words(text: &'static str, strike: Strike) -> Phrase {
    let (mine, theirs) = strike.words();
    let mut phrase = Phrase::from("");
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('#') {
        phrase = phrase.then(before);
        (phrase, rest) = match after.split_at_checked(1) {
            Some(("w", after)) => (phrase.then(mine), after),
            Some(("W", after)) => (phrase.then(theirs), after),
            _ => unreachable!("words.rs has no other word: {text}"),
        };
    }
    phrase.then(rest)
}

/// One thing that is brittle breaks when somebody hits with it, or with another one while they wear
/// it: `BrittleCheck`.
fn breaks_what_is_brittle(scene: &mut impl Scene, by: CharacterId) {
    let world = scene.world();
    let worn = Slot::ALL.iter().filter_map(|slot| world.worn(by, *slot));
    let mut brittle = worn.filter_map(|item| {
        let is = world.item(item)?;
        (is.flags.has(ItemFlags::BRITTLE)).then_some((item, is))
    });
    let Some((item, is)) = brittle.next() else {
        return;
    };
    let mut text = is.short_description.as_bytes().to_vec();
    text.extend(b" shatters.\n\r");
    scene.tell(by, &text);
    scene.breaks(by, item);
}

/// Whether they try to flee once their wounds are bad enough. A probe tells this too.
pub(crate) fn runs_when_hurt(world: &World, who: CharacterId) -> bool {
    let is = world.character(who);
    is.is_some_and(|is| is.traits().flags.has(MonsterFlags::WIMPY))
        || world.has_chosen(who, PlayerFlags::WIMPY)
}

/// What is read of the state that somebody is in who lives, and what comes of it: they may flee, or
/// fall from their mount.
fn tell_how_they_are(scene: &mut impl Scene, who: CharacterId, blow: i32) {
    let Some(is) = scene.world().character(who) else {
        return;
    };
    let hit_points = is.life().hit_points();
    let texts = match is.life().position().known() {
        Some(Position::MortallyWounded) => {
            Some(("$n is mortally wounded.", "You are mortally wounded."))
        }
        Some(Position::Incapacitated) => Some(("$n is incapacitated.", "You are incapacitated.")),
        Some(Position::Stunned) => Some(("$n is stunned.", "You're stunned.")),
        _ => None,
    };
    if let Some((theirs, mine)) = texts {
        scene.act(&Act::new(theirs, who).hidden(), To::Room);
        scene.act(&Act::new(mine, who).felt(), To::Actor);
        return;
    }

    let much = scene.most(who).hit_points / 5;
    if blow > much {
        scene.act(&Act::new("That Really $CRHURT!$CN", who), To::Actor);
    }
    let is_weak = match scene.world().weak_at(who) {
        0 => hit_points < much && hit_points > 0,
        weak_at => hit_points <= weak_at.into(),
    };
    if is_weak {
        if scene.random().number(1, 2) == 2 {
            let text = "You wish that your wounds would stop $CRBLEEDING$CN so much!";
            scene.act(&Act::new(text, who), To::Actor);
        }
        if runs_when_hurt(scene.world(), who) {
            // Whoever asked for the damage finds out if they are gone.
            let _: Result<Here, Gone> = scene.flees(who);
        }
    }
    // Nobody falls from this, whatever comes of it. They only learn from it.
    let world = scene.world();
    let (rider, is_mounted) = (world.rider(who), world.mount(who).is_some());
    if is_mounted {
        let _ = riding::stays_on(scene, who, blow.wrapping_neg() / 2);
    }
    if let Some(rider) = rider {
        let _ = riding::stays_on(scene, rider, blow.wrapping_neg());
    }
}

/// Whoever was struck turns on whoever did it, if there is room: `SetVictFighting`.
pub fn strikes_back(scene: &mut impl Stage, who: CharacterId, by: CharacterId) {
    let world = scene.world_mut();
    world.accuse(by, who);
    let is_free = world.opponent(who).is_none() && is_up(world, who);
    if is_free && world.attackers(by).count() <= MOST_TO_FIGHT_BACK {
        begin(scene, who, by);
    }
}

/// `SetCharFighting`
fn joins(scene: &mut impl Scene, by: CharacterId, who: CharacterId) {
    let world = scene.world();
    if is_up(world, by) && world.opponent(by).is_none() {
        begin(scene, by, who);
    }
}

fn is_up(world: &World, who: CharacterId) -> bool {
    let position = world.character(who).map(|is| is.life().position());
    position.is_some_and(|now| now.number() > Position::Stunned as i8)
}

#[cfg(kani)]
mod proofs {
    use super::{RoomNumber, Team, Way, flag_protects};

    #[kani::proof]
    fn only_teammates_on_the_field_are_spared() {
        let at: Option<i64> = kani::any();
        let [one, other]: [i64; 2] = kani::any();
        let shot: bool = kani::any();
        let way = if shot { Way::FromAfar } else { Way::ByHand };
        let spare = flag_protects(way, at.map(RoomNumber), || [one, other].map(Team::number));

        let field = matches!(at, Some(33300..=33398));
        assert!(spare == (!shot && field && one != 0 && one == other));
        kani::cover!(
            spare && one < 0 && at == Some(33300),
            "negative at the start"
        );
        kani::cover!(spare && one > 0 && at == Some(33398), "positive at the end");
        kani::cover!(
            shot && field && one == other && one != 0,
            "a shot at a teammate"
        );
    }
}
