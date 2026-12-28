//! One blow with a weapon, claws, teeth or the bare hands: `root_hit` and what it calls in fight.c.

use crate::channels::log::{all_gods_read, the_file_has};
use rules::blows::{Sight, Striker, Struck, chance_to_hit};
use rules::flags::AffectFlags;
use rules::position::Position;

use super::damage::{is_affected, name_of};
use super::means::{backstabs, damage_of_strength};
use super::{Breaks, Fate, Means, Scene, Strike, begin, damage, shot, stop};
use crate::class::Class;
use crate::effects::change::On;
use crate::effects::lasting::Hands;
use crate::find::unseen::real_names;
use crate::random::Random;
use crate::riding;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::spells::within;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, ItemId, World};

/// Which blow it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blow {
    Plain,
    /// With what they hold in the other hand: `SKILL_DUAL_WIELD`.
    OffHand,
    /// `SKILL_BACKSTAB`
    Backstab,
    /// With something that flies. Whoever sent it does not begin to fight: `MissileHit`.
    Missile,
}

/// Around somebody there is room for so many who strike them, or whom they strike.
const ROOM: usize = 25;

/// With what somebody strikes this time.
struct Weapon {
    item: Option<ItemId>,
    strike: Strike,
}

/// What comes of a blow, before any damage.
enum Comes {
    Hit,
    Miss,
    /// The other one was not there, or held something against it. That was read already.
    Avoided,
}

/// Somebody strikes somebody once, if they can.
pub fn strike(scene: &mut impl Scene, by: CharacterId, who: CharacterId, blow: Blow) {
    if !can_strike(scene, by, who) {
        return;
    }
    let Some(weapon) = weapon(scene, by, blow) else {
        return;
    };
    let with = Means::Strike(weapon.strike);
    match comes(scene, by, who) {
        Comes::Hit => lands(scene, by, who, blow, &weapon),
        Comes::Miss => {
            let _ = hurts(scene, by, who, 0, with, blow);
        }
        Comes::Avoided => {
            let world = scene.world();
            if world.attackers(by).count() < 11 && world.opponent(who).is_none() {
                begin(scene, who, by);
            }
            let world = scene.world();
            if world.attackers(who).count() < 6 && world.opponent(by).is_none() {
                begin(scene, by, who);
            }
        }
    }
}

fn hurts(
    scene: &mut impl Scene,
    by: CharacterId,
    who: CharacterId,
    points: i32,
    with: Means,
    blow: Blow,
) -> Fate {
    match blow {
        Blow::Missile => shot(scene, by, who, points, with),
        _ => damage(scene, by, who, points, with),
    }
}

/// `HitCheckDeny`
fn can_strike(scene: &mut impl Scene, by: CharacterId, who: CharacterId) -> bool {
    let world = scene.world();
    let (Some(_), Some(struck)) = (world.character(by), world.character(who)) else {
        return false;
    };
    let is_dead = struck.life().lies_dead();
    let (here, there) = (world.room_of(by), world.room_of(who));
    let number = |room| {
        let room = Option::and_then(room, |room| world.room(room));
        room.map_or(-1, |room| room.number().0)
    };
    let is_peaceful = |room| {
        world
            .room(room)
            .is_some_and(|is| is.flags.has(RoomFlags::PEACEFUL))
    };
    let why_not = if here.is_some_and(is_peaceful) {
        let room = number(here);
        Some(format!("hit() called in PEACEFUL room [{room}]").into_bytes())
    } else if here != there {
        let mut text = b"NOT in same room when fighting : ".to_vec();
        text.extend(name_of(world, by));
        text.extend(b", ");
        text.extend(name_of(world, who));
        text.extend(format!(", [{}, {}]", number(here), number(there)).as_bytes());
        Some(text)
    } else {
        None
    };
    if let Some(why_not) = why_not {
        the_file_has(scene, &why_not);
        stop(scene, by);
        return false;
    }

    let fights_them = world.opponent(by) == Some(who);
    if !fights_them && world.attackers(who).count() >= ROOM {
        scene.tell(by, "You can't attack them,  no room!\n\r");
        return false;
    }
    let is_their_fight = fights_them || world.opponent(who) == Some(by);
    if !is_their_fight && world.attackers(by).count() >= ROOM {
        scene.tell(by, "There are too many other people in the way.\n\r");
        return false;
    }
    if by == who || is_dead {
        return false;
    }

    let (rider, ease) = match (world.mount(by), world.rider(by)) {
        (Some(_), _) => (by, -5),
        (None, Some(rider)) => (rider, -10),
        (None, None) => return true,
    };
    let stays = riding::stays_on(scene, rider, ease);
    if !stays {
        riding::falls_off(scene, rider);
    }
    stays
}

/// How somebody strikes who holds no weapon: `bare_hands` in handler.c.
fn bare_hands(world: &World, who: CharacterId) -> Strike {
    let formed = world.character(who).and_then(|who| who.causes().hands());
    match formed {
        Some(Hands::Hammers) => Strike::Crush,
        Some(Hands::Blades) => Strike::Slash,
        Some(Hands::Lances) => Strike::Pierce,
        Some(Hands::Claws) => Strike::Claw,
        None => Strike::Hit,
    }
}

/// None if they cannot strike so.
fn weapon(scene: &mut impl Stage, by: CharacterId, blow: Blow) -> Option<Weapon> {
    let world = scene.world();
    let slot = match blow {
        Blow::OffHand => Slot::Held,
        _ => Slot::Wielded,
    };
    let (item, strike) = match weapon_in(world, by, slot) {
        Some((item, strike)) => (Some(item), strike),
        None if blow == Blow::OffHand && world.worn(by, slot).is_some() => {
            let mut text = real_names(world, by).to_vec();
            text.extend(b": using dual wield without a weapon...");
            all_gods_read(scene, &text);
            return None;
        }
        None if blow == Blow::OffHand => (None, Strike::Hit),
        None => (None, bare_hands(world, by)),
    };
    Some(Weapon { item, strike })
}

fn weapon_in(world: &World, who: CharacterId, slot: Slot) -> Option<(ItemId, Strike)> {
    let item = world.worn(who, slot)?;
    let is = world.item(item)?;
    (is.kind == ItemKind::Weapon.into()).then(|| (item, Strike::of_weapon(is.values[3])))
}

/// The weapon that somebody wields, and how it strikes. None if it is something else.
pub(crate) fn wields(world: &World, who: CharacterId) -> Option<(ItemId, Strike)> {
    weapon_in(world, who, Slot::Wielded)
}

/// How much somebody does to each around them as they whirl around with this weapon: `do_flail`. It never
/// snaps. None if they are gone.
pub(crate) fn whirls(scene: &mut impl Stage, who: CharacterId, weapon: ItemId) -> Option<i32> {
    let world = scene.world();
    let power = Power::of(world, who, Some(weapon))?;
    let wisdom = world.abilities_of(who)?.wisdom();
    Some(power.whirls(wisdom, scene.random()))
}

/// `HitOrMiss`
fn comes(scene: &mut impl Scene, by: CharacterId, who: CharacterId) -> Comes {
    let world = scene.world();
    let (Some(striker), Some(struck)) = (world.character(by), world.character(who)) else {
        return Comes::Miss;
    };
    let (mine, theirs) = (striker.life().level(), struck.life().level());
    let position = struck.life().position().number();
    let is_caught = struck.causes().effects().any_of(Skill::Web.number() as i16);
    if is_affected(world, who, AffectFlags::PARALYSIS)
        || is_caught
        || position < Position::Fighting as i8
    {
        return Comes::Hit;
    }

    if is_affected(world, who, AffectFlags::ILLUSION) && is_drawn(scene, theirs / 10) {
        let act = |text| Act::new(text, who).towards(by);
        scene.act(&act("$Cw$N attacks an illusion of $n$CN"), To::Room);
        scene.act(&act("$N misses"), To::Actor);
        scene.act(&act("$CwYour blow lands on an illusion$CN"), To::Other);
        return Comes::Avoided;
    }
    let world = scene.world();
    let has_shield = world.worn(who, Slot::Shield).is_some();
    let blocks = has_shield && knows(world, who, Skill::ShieldBlock) != 0;
    if blocks && is_drawn(scene, theirs / 20) {
        let act = |text| Act::new(text, who).towards(by);
        scene.act(&act("$Cc$n blocks $N's hit with $s shield"), To::Room);
        scene.act(&act("$Cc$N is blocked by your shield"), To::Actor);
        scene.act(&act("$CcYour blow is deflected by $n's shield"), To::Other);
        return Comes::Avoided;
    }
    if let Some(chance) = chance_to_dodge(scene.world(), who, mine, theirs)
        && chance >= scene.random().percent()
    {
        let act = |text| Act::new(text, who).towards(by);
        scene.act(&act("$Cb$n dodges $N$CN"), To::Room);
        scene.act(&act("$CbYou dodge $N$CN"), To::Actor);
        scene.act(&act("$Cb$n dodges$CN"), To::Other);
        return Comes::Avoided;
    }

    let world = scene.world();
    let is_blind = is_affected(world, by, AffectFlags::BLIND);
    let learned = knows(world, by, Skill::BlindFighting);
    let sight = sight_of(scene.random(), is_blind, learned);
    let world = scene.world();
    let dexterity = |one| world.abilities_of(one).map_or(1, |has| has.dexterity());
    let striker = Striker {
        level: mine,
        hit_bonus: world.numbers_of(by).map_or(0, |has| has.hit_bonus),
        dexterity: dexterity(by),
        sight,
    };
    let struck = Struck {
        level: theirs,
        armor: world.numbers_of(who).map_or(0, |has| has.armor),
        dexterity: dexterity(who),
        attackers: world.attackers(who).count() as u32,
    };
    match hits(scene.random(), striker, struck) {
        true => Comes::Hit,
        false => Comes::Miss,
    }
}

/// How whoever strikes finds the other one. Only a blind one who has learned to fight so draws for it.
pub fn sight_of(random: &mut impl Random, is_blind: bool, learned: u8) -> Sight {
    match learned {
        _ if !is_blind => Sight::Sees,
        0 => Sight::Blind,
        learned if random.number(1, 101) > learned.into() => Sight::Blind,
        _ => Sight::Feels,
    }
}

/// Whether a blow hits somebody who can defend themselves and does not avoid it: the end of
/// `HitOrMiss`. That this and [`sight_of`] draw and decide as the server does is proved
/// (`equal::hits`).
pub fn hits(random: &mut impl Random, striker: Striker, struck: Struck) -> bool {
    random.number(1, 100) < chance_to_hit(striker, struck)
}

/// Whether two numbers are the same: one up to `most`, and one up to 5.
fn is_drawn(scene: &mut impl Scene, most: u8) -> bool {
    let number = scene.random().number(1, most.into());
    number == scene.random().number(1, 5)
}

/// How well somebody has learned something. A monster has learned nothing.
fn knows(world: &World, who: CharacterId, skill: Skill) -> u8 {
    world.skill_of(who, skill).unwrap_or(0)
}

/// How often of a hundred times somebody gets out of the way. None for who never tries: a monster
/// that was never taught anything, without the spell.
///
/// The server works with `float`, and so does this: a tenth of a percent decides at times.
fn chance_to_dodge(world: &World, who: CharacterId, mine: u8, theirs: u8) -> Option<i32> {
    let has_spell = is_affected(world, who, AffectFlags::DODGE);
    if !has_spell && !world.can_know(who) {
        return None;
    }
    let dexterity = world.abilities_of(who)?.dexterity();
    let learned = (!has_spell).then(|| knows(world, who, Skill::Dodge));
    Some(dodges(
        dexterity,
        learned,
        i32::from(mine) - i32::from(theirs),
    ))
}

/// How often of a hundred times somebody of this dexterity gets out of the way. `learned` is none for
/// a spell, which is as good as the best skill. `above` is by how many levels whoever strikes is
/// better.
pub fn dodges(dexterity: u8, learned: Option<u8>, above: i32) -> i32 {
    let times = |chance: f32, by: f64| (f64::from(chance) * by) as f32;
    let mut chance = 0.4_f32;
    if dexterity <= 18 {
        chance = times(chance, f64::from(dexterity) / 18.0);
    }
    if let Some(learned) = learned {
        chance = times(chance, f64::from(learned) / 100.0);
    }
    if above > 11 {
        chance = 0.1;
    }
    let part = f64::from((10 - above.max(0)) as f32) / 10.0;
    times(times(chance, part), 100.0) as i32
}

/// What a blow can do that hits, with a weapon or the bare hands. To ask this changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    /// Of strength and of all that somebody has on.
    bonus: i32,
    dice: i32,
    /// Without any, a weapon snaps when it hits: [`Power::snaps`].
    sides: i32,
    is_weapon: bool,
    /// Whoever is berserk hits harder, by a hundredth for each level. A monster that was never taught
    /// anything does not.
    rage: Option<u8>,
}

impl Power {
    /// Of somebody with this weapon, or with none. None if they are gone.
    pub fn of(world: &World, who: CharacterId, weapon: Option<ItemId>) -> Option<Power> {
        let is = world.character(who)?;
        let numbers = world.numbers_of(who)?;
        let weapon = weapon.and_then(|weapon| world.item(weapon));
        let (dice, sides) = match weapon {
            Some(weapon) => (weapon.values[1], weapon.values[2]),
            None => (numbers.dice.into(), numbers.sides.into()),
        };
        let rages = world.can_know(who) && is_affected(world, who, AffectFlags::BERSERK);
        Some(Power {
            bonus: bonus_of(world, who)?,
            dice,
            sides,
            is_weapon: weapon.is_some(),
            rage: rages.then(|| is.life().level()),
        })
    }

    pub fn snaps(&self) -> bool {
        self.is_weapon && self.sides <= 0
    }

    /// How much one blow does: `GetWeaponDam`.
    pub fn draw(&self, random: &mut impl Random) -> i32 {
        let drawn = match self.snaps() {
            true => 1,
            false => random.dice(self.dice, self.sides),
        };
        let points = self.bonus.wrapping_add(drawn);
        let more = self.rage.map_or(0, |level| {
            (f64::from(points) * (f64::from(level) / 100.0)) as i32
        });
        points.wrapping_add(more).max(1)
    }

    /// Whoever is berserk hits harder the less wise they are, and that is more than in [`Power::draw`].
    fn whirls(&self, wisdom: u8, random: &mut impl Random) -> i32 {
        let drawn = random.dice(self.dice, self.sides);
        let points = self.bonus.wrapping_add(drawn);
        let more = self.rage.map_or(0, |level| {
            let wild = 1.0 - f64::from(wisdom) / 25.0;
            (f64::from(points) * (f64::from(level) / 100.0 + wild)) as i32
        });
        let luck = random.number(1, 101) * 5;
        points.wrapping_add(more).wrapping_add(luck).max(1)
    }
}

/// What strength and all that somebody has on add to a blow.
fn bonus_of(world: &World, who: CharacterId) -> Option<i32> {
    let strength = world.abilities_of(who)?.strength_step();
    let on = world.numbers_of(who)?.damage_bonus;
    Some(damage_of_strength(strength) + i32::from(on))
}

/// How much a blow of somebody does with what they wield, and how they strike, when it is sure to
/// hit: `GetWeaponType` and `LandWeapon`. The weapon may break of it. None if they are gone.
pub fn sure(scene: &mut impl Breaks, by: CharacterId) -> Option<(i32, Strike)> {
    let weapon = weapon(scene, by, Blow::Plain)?;
    Some((swings(scene, by, &weapon)?, weapon.strike))
}

/// `LandWeapon`
fn swings(scene: &mut impl Breaks, by: CharacterId, weapon: &Weapon) -> Option<i32> {
    let power = Power::of(scene.world(), by, weapon.item)?;
    let points = power.draw(scene.random());
    if let Some(item) = weapon.item.filter(|_| power.snaps()) {
        let act = Act::new("$p snaps into pieces!", by).with(item).hidden();
        scene.act(&act, To::Actor);
        scene.act(&act, To::Room);
        scene.breaks(by, item);
    }
    Some(points)
}

/// HitVictim takes one draw for a surviving target and a positive blow.
/// WeaponSpell checks the kind of strike after that draw.
fn tries_a_spell(fate: Fate, points: i32, strike: Strike, roll: impl FnOnce() -> i32) -> bool {
    fate == Fate::Lives && points > 0 && roll() < 3 && strike != Strike::Hit
}

/// A blow that hits: `HitVictim`.
fn lands(scene: &mut impl Scene, by: CharacterId, who: CharacterId, blow: Blow, weapon: &Weapon) {
    // Also what breaks in this blow lets its spells out.
    let spells = weapon.item.map(|item| spells_of(scene.world(), item));
    let Some(points) = swings(scene, by, weapon) else {
        return;
    };

    let (points, with) = match blow {
        Blow::Backstab => {
            let levels = scene.world().character(by).map(|is| is.life().levels());
            let times = backstabs(levels.map_or(0, |levels| levels.of(Class::Thief)));
            // What strength and items add counts once, but for those of a weapon that has just
            // snapped, as in the server.
            let bonus = bonus_of(scene.world(), by).unwrap_or_default();
            let more = (points - bonus).wrapping_mul(times - 1);
            (points.wrapping_add(more), Means::Skill(Skill::Backstab))
        }
        _ => (points, Means::Strike(weapon.strike)),
    };
    let fate = hurts(scene, by, who, points, with, blow);
    if tries_a_spell(fate, points, weapon.strike, || scene.random().number(1, 10)) {
        let wields = || scene.world().worn(by, Slot::Wielded);
        let spells = spells.or_else(|| Some(spells_of(scene.world(), wields()?)));
        let world = scene.world();
        if let Some((words, spells)) = spells
            && world.room_of(by) == world.room_of(who)
        {
            for spell in spells {
                lets_out(scene, by, who, &words, spell);
            }
        }
    }
}

/// The words for a weapon, and the numbers of the spells in it.
fn spells_of(world: &World, weapon: ItemId) -> (Vec<u8>, Vec<i64>) {
    let Some(is) = world.item(weapon) else {
        return Default::default();
    };
    let spells = is.effects.iter().filter(|effect| effect.is_on(On::Weapon));
    let name = is.name.as_bytes().to_vec();
    (name, spells.map(|effect| effect.by).collect())
}

/// One of the spells of a weapon goes off, if none before it was the end of either: `WeaponSpell`. One can have
/// taken them to different rooms, and the next finds them there.
fn lets_out(scene: &mut impl Scene, by: CharacterId, who: CharacterId, words: &[u8], spell: i64) {
    let world = scene.world();
    if ![by, who].iter().all(|one| world.character(*one).is_some()) {
        return;
    }
    let Some(unleashed) = within::of_a_weapon(world, spell, by, who) else {
        let mut text = format!("Illegal weapon spell: {spell} on ").into_bytes();
        text.extend(words);
        return all_gods_read(scene, &text);
    };
    if !within::fades(scene, by) {
        scene.lets_out(unleashed);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Fate, Strike, tries_a_spell};

    #[kani::proof]
    fn only_a_positive_blow_on_a_survivor_draws_for_a_spell() {
        let lives: bool = kani::any();
        let fate = if lives { Fate::Lives } else { Fate::Died };
        let points: i32 = kani::any();
        let kind = usize::from(kani::any::<u8>());
        kani::assume(kind < Strike::ALL.len());
        let strike = Strike::ALL[kind];
        let number: i32 = kani::any();
        kani::assume((1..=10).contains(&number));

        let mut asked = false;
        let tries = tries_a_spell(fate, points, strike, || {
            asked = true;
            number
        });

        assert_eq!(asked, lives && points >= 1);
        assert_eq!(tries, asked && matches!(number, 1 | 2) && kind != 0);
        kani::cover!(lives && points == 0 && strike == Strike::Stab && !asked);
        kani::cover!(lives && points < 0 && strike == Strike::Stab && !asked);
        kani::cover!(points == 1 && strike == Strike::Stab && tries);
        kani::cover!(asked && strike == Strike::Hit && number == 1 && !tries);
        kani::cover!(!lives && points > 0 && !asked);
    }
}
