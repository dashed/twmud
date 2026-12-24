//! What a spell does when it goes off, whether somebody casts it, reads it, drinks it or lets it
//! out of a wand.
//!
//! Most spells are a few kinds of doing with other numbers and words. So what each does is an entry
//! in a table, and one function carries out all entries of a kind. No spell writes anything itself:
//! it says who is hurt, who is under what from now on and what is read, and the owner of each does
//! it: the fight, the [`World`] and [`crate::telling`].

use super::gives::{self, Gives, Ward};
use super::harm::{self, Harm};
use super::saving::{Saver, Saving};
use crate::class::Classes;
use crate::random::Random;
use crate::sight::is_immortal;
use crate::skills::{Skill, Targets};
use crate::telling::{Act, Connections, Line, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, World};

/// What lets a spell out: `SPELL_TYPE_*` in spells.h.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Spell,
    Potion,
    Wand,
    Staff,
    Scroll,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Spell,
        Source::Potion,
        Source::Wand,
        Source::Staff,
        Source::Scroll,
    ];
}

/// A spell that goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Working {
    pub spell: Skill,
    /// How strong it is: the level of who casts it, or what the item says.
    pub level: u8,
    pub source: Source,
    pub caster: CharacterId,
    pub on: Option<CharacterId>,
}

/// What there has to be around the caster, and what they read if it is not so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs(pub &'static [(Around, &'static str)]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    /// The room is not indoors.
    Outdoors,
    Wilderness,
    Rain,
    /// The sun is up.
    Daylight,
    /// They ride nobody.
    OnFoot,
}

/// Whether somebody lives on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "nothing more can be done to somebody who has died"]
pub enum Fate {
    Lives,
    Died,
}

/// What a spell asks of the rest of the game, besides telling and the world. Each of these belongs
/// to the part that is named.
pub trait Magic: Connections {
    fn world_mut(&mut self) -> &mut World;
    fn random(&mut self) -> &mut impl Random;
    /// Also a monster can have one.
    fn classes(&self, who: CharacterId) -> Classes;

    // The weather and the calendar.

    /// Rain, snow or worse.
    fn is_raining(&self) -> bool;
    /// From the end of the dusk to the dawn.
    fn is_night(&self) -> bool;

    // The fight.

    /// `can_pkill`
    fn may_fight(&self, attacker: CharacterId, victim: CharacterId) -> bool;
    fn is_fighting(&self, who: CharacterId) -> bool;
    /// Whoever does not fight yet turns on somebody: `set_fighting`.
    fn attacks(&mut self, who: CharacterId, whom: CharacterId);
    /// Somebody hurts somebody with a spell. A fight comes of it, and death may.
    fn hurt(&mut self, by: CharacterId, who: CharacterId, points: i32, with: Skill) -> Fate;
    /// Some of the power stays around the caster for a moment, for monks to take.
    fn leaves_a_charge(&mut self, caster: CharacterId, on: CharacterId, spell: Skill);

    // The programs.

    /// A monster may have one for this spell.
    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Skill);
}

/// Nothing here knows what this spell does. TODO(#20): when all are here, this goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotHere(pub Skill);

/// What a spell does, by what it is.
#[derive(Clone, Copy, Debug)]
pub enum Doing {
    Harms(&'static Harm),
    Gives(&'static Gives),
    Wards(&'static Ward),
    /// Another spell, for everybody in the group of the caster.
    ForTheGroup(Skill),
}

/// None if nothing here knows it yet.
pub fn doing(spell: Skill) -> Option<Doing> {
    let group = |spell| Some(Doing::ForTheGroup(spell));
    match spell {
        Skill::GroupArmor => group(Skill::Armor),
        Skill::GroupInvisible => group(Skill::Invisibility),
        Skill::GroupDetectInvisible => group(Skill::DetectInvisibility),
        Skill::GroupSight => group(Skill::TrueSight),
        Skill::GroupWaterBreath => group(Skill::WaterBreath),
        _ => (harm::of(spell).map(Doing::Harms))
            .or_else(|| gives::of(spell).map(Doing::Gives))
            .or_else(|| gives::ward(spell).map(Doing::Wards)),
    }
}

/// Does all that a spell does: `do_spell` in spells.c, and the function of the spell in magic.c.
/// Whoever it was for may have died of it, and is not in the world any more then.
pub fn work(stage: &mut impl Magic, working: Working) -> Result<Fate, NotHere> {
    let doing = doing(working.spell).ok_or(NotHere(working.spell))?;
    let Working { caster, on, .. } = working;
    match working.source {
        Source::Spell | Source::Scroll | Source::Wand => {
            one(stage, working, doing, Some(on.unwrap_or(caster)));
        }
        Source::Potion => one(stage, working, doing, Some(caster)),
        Source::Staff if working.spell.terms().targets.has(Targets::AREA) => {
            one(stage, working, doing, on);
        }
        Source::Staff => around(stage, working, doing),
    }
    Ok(
        match on.is_none_or(|on| stage.world().character(on).is_some()) {
            true => Fate::Lives,
            false => Fate::Died,
        },
    )
}

fn one(stage: &mut impl Magic, working: Working, doing: Doing, on: Option<CharacterId>) {
    let working = Working { on, ..working };
    match (doing, on) {
        (Doing::Harms(harm), _) => harm::carry_out(stage, working, harm),
        (Doing::Gives(gives), Some(target)) => gives::carry_out(stage, working, target, gives),
        (Doing::Wards(ward), Some(target)) => gives::put_ward(stage, working, target, ward),
        (Doing::ForTheGroup(spell), _) => for_the_group(stage, working, spell),
        (Doing::Gives(_) | Doing::Wards(_), None) => (),
    }
}

fn for_the_group(stage: &mut impl Magic, working: Working, spell: Skill) {
    let Some(doing) = doing(spell) else { return };
    let working = Working { spell, ..working };
    for who in people_around(stage, working.caster) {
        if in_group(stage.world(), working.caster, who) {
            one(stage, working, doing, Some(who));
        }
    }
}

/// Everybody in the room of somebody, whoever came last first.
fn people_around(stage: &impl Magic, who: CharacterId) -> Vec<CharacterId> {
    let world = stage.world();
    let room = world.room_of(who);
    room.map(|room| world.people(room).collect())
        .unwrap_or_default()
}

/// For everybody in the room but gods and the caster's own group: `do_area_attack` in utility.c.
fn around(stage: &mut impl Magic, working: Working, doing: Doing) {
    let room = stage.world().room_of(working.caster);
    for who in people_around(stage, working.caster) {
        let is_there = stage.world().room_of(who) == room;
        if is_there && !is_god(stage, who) && !in_group(stage.world(), working.caster, who) {
            one(stage, working, doing, Some(who));
        }
    }
}

/// Whether two are in the same group, one of them leads it or rides the other: `in_group` in
/// utility.c.
pub(super) fn in_group(world: &World, one: CharacterId, other: CharacterId) -> bool {
    use crate::world::flags::AffectFlags;
    let grouped = |who| {
        let flags = world.flags_of(who);
        flags.is_some_and(|flags| flags.affected.has(AffectFlags::GROUP))
    };
    let (leader, others) = (world.leader(one), world.leader(other));
    if one == other {
        return true;
    }
    if (leader.is_none() && others.is_none()) || !grouped(one) || !grouped(other) {
        return false;
    }
    is_following(world, one, other)
}

/// Whether one of them follows the other, or both the same, or one rides the other:
/// `is_following` in utility.c.
pub(super) fn is_following(world: &World, one: CharacterId, other: CharacterId) -> bool {
    let (leader, others) = (world.leader(one), world.leader(other));
    one != other
        && (others == Some(one)
            || leader == Some(other)
            || (leader.is_some() && leader == others)
            || world.mount(one) == Some(other)
            || world.rider(one) == Some(other))
}

impl Needs {
    /// Whether all of it is so. If not, the caster reads what is missing.
    pub(super) fn are_met(self, stage: &mut impl Magic, caster: CharacterId) -> bool {
        for (around, text) in self.0 {
            if !is_around(stage, caster, *around) {
                reads(stage, caster, text);
                return false;
            }
        }
        true
    }
}

fn is_around(stage: &impl Magic, who: CharacterId, what: Around) -> bool {
    let world = stage.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    let sector = room.and_then(|room| room.sector.known());
    match what {
        Around::Outdoors => room.is_some_and(|room| !room.flags.has(RoomFlags::INDOORS)),
        Around::Wilderness => matches!(
            sector,
            Some(
                Sector::Field | Sector::Forest | Sector::Hills | Sector::Mountain | Sector::Desert
            )
        ),
        Around::Rain => stage.is_raining(),
        Around::Daylight => !stage.is_night(),
        Around::OnFoot => world.mount(who).is_none(),
    }
}

/// The highest of all their classes: `GetMaxLevel`. Nobody has 0.
pub(super) fn level_of(world: &World, who: CharacterId) -> u8 {
    world.character(who).map_or(0, |who| who.life().level())
}

/// `IS_IMMORTAL`
pub(super) fn is_god(stage: &impl Magic, who: CharacterId) -> bool {
    let character = stage.world().character(who);
    character.is_some_and(|character| is_immortal(character, &stage.rank(who)))
}

/// Whether somebody is under this spell: `affected_by_spell`.
pub(super) fn is_under(world: &World, who: CharacterId, spell: Skill) -> bool {
    let one = world.character(who);
    one.is_some_and(|one| one.causes().effects().any_of(spell.number() as i16))
}

/// Somebody reads this. The server sends a text that has colors in another way than one without.
pub(super) fn reads(stage: &mut impl Magic, who: CharacterId, text: &'static str) {
    stage.tell(
        who,
        match text.contains("$C") {
            true => Line::Colored(text.as_bytes()),
            false => Line::Plain(text.as_bytes()),
        },
    );
}

/// For all others in the room. If it is `hidden`, only for those who see who does it.
pub(super) fn show(stage: &mut impl Magic, text: &'static str, actor: CharacterId, hidden: bool) {
    let act = Act {
        hidden,
        ..Act::new(text, actor)
    };
    stage.act(&act, To::Room);
}

/// For the one who does it.
pub(super) fn show_actor(stage: &mut impl Magic, text: &'static str, actor: CharacterId) {
    stage.act(&Act::new(text, actor), To::Actor);
}

/// Whether somebody saves themselves from this: `ImpSaveSpell`.
pub(super) fn saves(stage: &mut impl Magic, who: CharacterId, saving: Saving, bonus: i32) -> bool {
    let Some(numbers) = stage.world().numbers_of(who) else {
        return true;
    };
    let saver = Saver {
        levels: &stage.classes(who).levels,
        throws: &numbers.saving_throws,
        is_immortal: is_god(stage, who),
    };
    saver.saves(saving, bonus, stage.random())
}
