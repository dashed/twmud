//! What a spell does when it goes off, whether somebody casts it, reads it, drinks it or lets it
//! out of a wand.
//!
//! Most spells are a few kinds of doing with other numbers and words. So what each does is an entry
//! in a table, and one function carries out all entries of a kind. No spell writes anything itself:
//! it says who is hurt, who is under what from now on and what is read, and the owner of each does
//! it: the fight, the [`World`] and [`crate::telling`].

use super::blows;
use super::company::{self, Raises, Summons};
use super::copies;
use super::ends;
use super::forms;
use super::gives::{self, Gives, Ward};
use super::harm::{self, Harm};
use super::heals::{self, Heals};
use super::locate;
use super::makes::{self, Makes};
use super::moves::{self, Move};
use super::returns;
use super::saving::{Saver, Saving};
use super::skies;
use super::things;
use super::together;
use crate::calendar::weather::Sky;
use crate::channels::log::all_gods_read;
use crate::class::Classes;
use crate::doors;
use crate::effects::race;
pub use crate::fight::Fate;
use crate::fight::{Breaks, Flees, Means, Strikes};
use crate::movement::Arrives;
use crate::newcomers::Making;
use crate::player;
use crate::save::Writable;
use crate::session::Name;
use crate::sight::is_immortal;
use crate::skills::{Skill, Targets};
use crate::telling::{Act, Line, Stage, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::{CannotPut, CharacterId, ItemId, Missing, RoomId, World};
use crate::world::number::MonsterNumber;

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

/// What a spell is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal<'a> {
    Somebody(CharacterId),
    Something(ItemId),
    /// What stood behind the name of the spell: for one that is on nobody and nothing around.
    Words(&'a [u8]),
}

/// A spell that goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Working<'a> {
    pub spell: Skill,
    /// How strong it is: the level of who casts it, or what the item says.
    pub level: u8,
    pub source: Source,
    pub caster: CharacterId,
    pub on: Option<Goal<'a>>,
}

/// What there has to be around the caster, and what they read if it is not so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs(pub &'static [(Around, &'static str)]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    /// The room is not indoors.
    Outdoors,
    Wilderness,
    /// The same without a desert.
    Wilds,
    Rain,
    /// The sun is up.
    Daylight,
    Night,
    /// They ride nobody.
    OnFoot,
}

/// What a spell asks of the rest of the game, besides telling and the world. Each of these belongs
/// to the part that is named.
pub trait Magic: player::saving::Saving + Making + Arrives + Breaks + Flees + Strikes {
    // The weather.

    fn sky(&self) -> Sky;
    fn set_sky(&mut self, sky: Sky);
    /// In this month it rains. In others it snows: `it_rains`.
    fn is_warm(&self) -> bool;
    /// From the end of the dusk to the dawn.
    fn is_night(&self) -> bool;

    // The fight.

    /// Somebody begins to fight somebody: `set_fighting`. Whoever fights already goes on with that, and it
    /// is noted for those who run the server. A spell asks first: [`turns_on`].
    fn attacks(&mut self, who: CharacterId, whom: CharacterId);
    /// The same, if they are no worse than asleep and fewer than six attack that one:
    /// `SetVictFighting`.
    fn strikes_back(&mut self, who: CharacterId, whom: CharacterId);
    /// They fight nobody any more, and nobody in their room fights them: `stop_opponents` and
    /// `stop_fighting`.
    fn leaves_the_fight(&mut self, who: CharacterId);
    /// They do not forget somebody: `AddHated`.
    fn hates(&mut self, who: CharacterId, whom: CharacterId);
    /// Somebody hurts somebody. A fight comes of it, and death may: [`fight::damage`](crate::fight::damage).
    fn hurt(&mut self, by: CharacterId, who: CharacterId, points: i32, with: Means) -> Fate;
    /// Somebody hurts themselves, and may die of it:
    /// [`fight::hurts_oneself`](crate::fight::hurts_oneself).
    fn hurts_oneself(&mut self, who: CharacterId, points: i32, with: Means);
    /// All read of somebody who strikes with this skill as of a blow that does so much, and it hurts
    /// nobody. Whoever is struck may run away from it: [`fight::shows`](crate::fight::shows).
    fn shows(&mut self, by: CharacterId, who: CharacterId, points: i32, skill: Skill);
    /// Some of the power stays around the caster for a moment, for monks to take.
    fn leaves_a_charge(&mut self, caster: CharacterId, on: CharacterId, spell: Skill);

    // The rest of the world.

    /// A new monster of this kind, which is nowhere yet: [`newcomers::monster`](crate::newcomers::monster).
    fn calls(&mut self, kind: MonsterNumber) -> Result<CharacterId, Missing>;
    /// Somebody has another one like this from now on: [`newcomers::copy`](crate::newcomers::copy).
    fn copies(&mut self, item: ItemId, for_whom: CharacterId) -> Result<ItemId, CannotPut>;

    /// The save of a player who is not in the world. None if there is none that can be read: the log says
    /// why. It goes back with [`away`](crate::player::away) only.
    fn last_save(&mut self, name: &Name) -> Option<Writable>;

    /// They say this, in the room where they are: [`speech::say`](crate::speech::say).
    fn says(&mut self, who: CharacterId, words: &'static str);

    // The programs.

    /// A monster may have one for this spell.
    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Skill);
}

/// What a spell does, by what it is.
#[derive(Clone, Copy, Debug)]
pub enum Doing {
    Harms(&'static Harm),
    Gives(&'static Gives),
    Wards(&'static Ward),
    /// Another spell, for everybody in the group of the caster.
    ForTheGroup(Skill),
    /// Dispel magic.
    Dispels,
    /// The same, for everybody around.
    Unweaves,
    /// Nobody around is hidden any more.
    Reveals,
    /// The gods strike somebody undead.
    Turns,
    Gusts,
    Webs,
    Heals(&'static Heals),
    Refreshes,
    GivesMana,
    /// The caster takes the wounds of somebody.
    TakesWounds,
    /// It takes hit points from somebody, and the caster gets half of them.
    Drains,
    /// Everybody in the group of the caster has enough to eat and to drink.
    Feasts,
    /// What a paladin gives by a potion.
    Blesses,
    Makes(&'static Makes),
    /// It makes what somebody wants.
    Creates,
    /// It says where things are.
    Locates,
    Moves(Move),
    /// It unlocks a door or a container.
    Unlocks,
    /// The caster wants another weather.
    ChangesTheSky,
    /// Somebody dead gets up.
    Raises(&'static Raises),
    /// A being comes out of a stone.
    Conjures,
    Summons(&'static Summons),
    /// Armor becomes a golem.
    Assembles,
    /// The caster sits on a mount that was not there before.
    Mounts,
    /// The caster gets the shape of what they name.
    Polymorphs,
    /// The caster becomes a tree.
    BecomesATree,
    /// It makes another thing like one that somebody has. The server has words for whoever wants to
    /// copy a person, but the spell is for things alone.
    Copies,
    /// Somebody dead lives again.
    BringsBack,
    /// Each room where they go becomes a forest, if somebody joins them.
    Enforests,
    /// Fire from the heavens, for which four have to come together.
    CallsFire,
    /// It is for things alone: see [`things::of`].
    OnlyForThings,
}

/// None for a skill that is no spell.
pub const fn doing(spell: Skill) -> Option<Doing> {
    Some(match spell {
        Skill::GroupArmor => Doing::ForTheGroup(Skill::Armor),
        Skill::GroupInvisible => Doing::ForTheGroup(Skill::Invisibility),
        Skill::GroupDetectInvisible => Doing::ForTheGroup(Skill::DetectInvisibility),
        Skill::GroupSight => Doing::ForTheGroup(Skill::TrueSight),
        Skill::GroupWaterBreath => Doing::ForTheGroup(Skill::WaterBreath),
        Skill::GroupFly => Doing::ForTheGroup(Skill::Fly),
        Skill::DispelMagic => Doing::Dispels,
        Skill::Unweave => Doing::Unweaves,
        Skill::FaerieFog => Doing::Reveals,
        Skill::Turn => Doing::Turns,
        Skill::Gust => Doing::Gusts,
        Skill::Web => Doing::Webs,
        Skill::GroupCureLight => Doing::ForTheGroup(Skill::CureLight),
        Skill::GroupHeal => Doing::ForTheGroup(Skill::Heal),
        Skill::Refresh => Doing::Refreshes,
        Skill::Mana => Doing::GivesMana,
        Skill::EmpathicHeal => Doing::TakesWounds,
        Skill::VampyricTouch => Doing::Drains,
        Skill::HeroesFeast => Doing::Feasts,
        Skill::Blessing => Doing::Blesses,
        Skill::MinorCreation => Doing::Creates,
        Skill::LocateObject => Doing::Locates,
        Skill::Teleport => Doing::Moves(Move::Anywhere),
        Skill::WordOfRecall => Doing::Moves(Move::Home),
        Skill::GroupRecall => Doing::Moves(Move::AllHome),
        Skill::AstralWalk => Doing::Moves(Move::ToTheStars),
        Skill::GroupAstral => Doing::Moves(Move::AllToTheStars),
        Skill::NatureWalk => Doing::Moves(Move::ThroughTheWilds),
        Skill::Summon => Doing::Moves(Move::Here),
        Skill::Knock => Doing::Unlocks,
        Skill::ControlWeather => Doing::ChangesTheSky,
        Skill::AnimateDead => Doing::Raises(&company::ANIMATE),
        Skill::Possession => Doing::Raises(&company::POSSESS),
        Skill::ConjureElemental => Doing::Conjures,
        Skill::MonsterSummoning => Doing::Summons(&company::MONSTERS),
        Skill::AnimalSummoning => Doing::Summons(&company::ANIMALS),
        Skill::Golem => Doing::Assembles,
        Skill::Mount => Doing::Mounts,
        Skill::PolymorphSelf => Doing::Polymorphs,
        Skill::Tree => Doing::BecomesATree,
        Skill::Clone => Doing::Copies,
        Skill::Resurrection => Doing::BringsBack,
        Skill::Enforest => Doing::Enforests,
        Skill::Inferno => Doing::CallsFire,
        _ => {
            if let Some(harm) = harm::of(spell) {
                Doing::Harms(harm)
            } else if let Some(gives) = gives::of(spell) {
                Doing::Gives(gives)
            } else if let Some(ward) = gives::ward(spell) {
                Doing::Wards(ward)
            } else if let Some(heals) = heals::of(spell) {
                Doing::Heals(heals)
            } else if let Some(makes) = makes::of(spell) {
                Doing::Makes(makes)
            } else if things::of(spell).is_some() {
                Doing::OnlyForThings
            } else {
                return None;
            }
        }
    })
}

/// No spell that somebody can cast is without what it does.
const _: () = {
    let mut place = 0;
    while place < Skill::ALL.len() {
        let spell = Skill::ALL[place];
        assert!(!spell.terms().is_cast || doing(spell).is_some());
        place += 1;
    }
};

/// Does all that a spell does: `do_spell` in spells.c, and the function of the spell in magic.c.
/// Whoever it was for may have died of it, and is not in the world any more then. A skill that is no spell
/// does nothing.
pub fn work(stage: &mut impl Magic, working: Working) -> Fate {
    let Some(doing) = doing(working.spell) else {
        return Fate::Lives;
    };
    let Working {
        spell, caster, on, ..
    } = working;
    let words = match on {
        Some(Goal::Words(words)) => words,
        _ => b"",
    };
    match (working.source, on) {
        // The server does not ask here what lets it out.
        _ if matches!(doing, Doing::Creates) => makes::create(stage, caster, words),
        _ if matches!(doing, Doing::Conjures) => company::conjure(stage, &working, words),
        _ if let Doing::Summons(summons) = doing => {
            company::summon(stage, &working, summons, words);
        }
        _ if matches!(doing, Doing::Polymorphs) => forms::polymorph(stage, &working, words),
        _ if matches!(doing, Doing::BecomesATree) => forms::become_a_tree(stage, &working),
        (Source::Spell | Source::Scroll | Source::Wand, _) if matches!(doing, Doing::Unlocks) => {
            doors::knock(stage, caster, words);
        }
        _ if matches!(doing, Doing::Unlocks) => all_gods_read(stage, "serious error in Knock."),
        (Source::Spell, _) if matches!(doing, Doing::ChangesTheSky) => {
            skies::change(stage, caster, words);
        }
        _ if matches!(doing, Doing::ChangesTheSky) => {
            all_gods_read(stage, "Serious screw-up in control weather!");
        }
        _ if let Doing::Moves(moves) = doing
            && moves.is_for_one() =>
        {
            moves::carry_out(stage, &working, moves);
        }
        // A potion is for whoever drinks it.
        (Source::Potion, _) | (Source::Spell | Source::Scroll | Source::Wand, None) => {
            one(stage, working, doing, Some(caster));
        }
        (Source::Staff, _) if !spell.terms().targets.has(Targets::AREA) => {
            around(stage, working, doing);
        }
        (_, Some(Goal::Something(item))) => {
            if let Doing::Raises(raises) = doing {
                company::raise(stage, &working, item, raises);
            } else if matches!(doing, Doing::BringsBack) {
                returns::bring_back(stage, &working, item);
            } else if matches!(doing, Doing::Copies) {
                copies::copy(stage, &working, item);
            } else if let Some(does) = things::of(spell) {
                things::carry_out(stage, &working, item, does);
            }
        }
        (_, Some(Goal::Words(words))) => {
            if matches!(doing, Doing::Locates) {
                locate::carry_out(stage, &working, words);
            }
        }
        (_, Some(Goal::Somebody(who))) => one(stage, working, doing, Some(who)),
        (Source::Staff, None) => one(stage, working, doing, None),
    }
    let is_dead = |on| match on {
        Goal::Somebody(who) => stage.world().character(who).is_none(),
        Goal::Something(_) | Goal::Words(_) => false,
    };
    match on.is_some_and(is_dead) {
        true => Fate::Died,
        false => Fate::Lives,
    }
}

/// Whether a spell reads for itself what stands behind its name, though it is for nobody.
pub(super) fn reads_the_line(spell: Skill) -> bool {
    matches!(
        doing(spell),
        Some(
            Doing::Creates
                | Doing::Unlocks
                | Doing::ChangesTheSky
                | Doing::Conjures
                | Doing::Summons(_)
                | Doing::Polymorphs
        )
    )
}

/// Another spell that comes with this one, for somebody.
pub(super) fn also(stage: &mut impl Magic, working: Working, spell: Skill, on: CharacterId) {
    if let Some(doing) = doing(spell) {
        one(stage, Working { spell, ..working }, doing, Some(on));
    }
}

fn one(stage: &mut impl Magic, working: Working, doing: Doing, on: Option<CharacterId>) {
    let working = Working {
        on: on.map(Goal::Somebody),
        ..working
    };
    match (doing, on) {
        (Doing::Harms(harm), _) => harm::carry_out(stage, working, on, harm),
        (Doing::ForTheGroup(spell), _) => for_the_group(stage, working, spell),
        (Doing::Unweaves, _) => ends::unweave(stage, &working),
        (Doing::Reveals, _) => ends::reveal(stage, working.caster),
        (Doing::Makes(makes), _) => makes::carry_out(stage, &working, makes),
        (Doing::Gives(gives), Some(target)) => gives::carry_out(stage, working, target, gives),
        (Doing::Wards(ward), Some(target)) => gives::put_ward(stage, working, target, ward),
        (Doing::Dispels, Some(target)) => ends::dispel(stage, &working, target),
        (Doing::Turns, Some(target)) => blows::turn(stage, &working, target),
        (Doing::Gusts, Some(target)) => blows::gust(stage, &working, target),
        (Doing::Webs, Some(target)) => blows::web(stage, &working, target),
        (Doing::Heals(what), Some(target)) => heals::carry_out(stage, working, target, what),
        (Doing::Refreshes, Some(target)) => heals::refresh(stage, working.level, target),
        (Doing::GivesMana, Some(target)) => heals::give_mana(stage, working.caster, target),
        (Doing::TakesWounds, Some(target)) => heals::take_wounds(stage, working, target),
        (Doing::Drains, Some(target)) => heals::drain(stage, working, target),
        (Doing::Feasts, _) => heals::feast(stage, working),
        (Doing::Blesses, _) => heals::bless(stage, working),
        (Doing::Moves(moves), _) => moves::carry_out(stage, &working, moves),
        (Doing::Assembles, _) => company::assemble(stage, &working),
        (Doing::Mounts, _) => company::mount(stage, &working),
        (Doing::Enforests, _) => together::enforest(stage, working.caster),
        (Doing::CallsFire, _) => together::call_fire(stage, working.caster),
        (
            Doing::Gives(_)
            | Doing::Wards(_)
            | Doing::Dispels
            | Doing::Turns
            | Doing::Gusts
            | Doing::Webs
            | Doing::Heals(_)
            | Doing::Refreshes
            | Doing::GivesMana
            | Doing::TakesWounds
            | Doing::Drains,
            None,
        )
        // For nobody.
        | (
            Doing::Creates
            | Doing::Locates
            | Doing::Unlocks
            | Doing::ChangesTheSky
            | Doing::Raises(_)
            | Doing::Conjures
            | Doing::Summons(_)
            | Doing::Polymorphs
            | Doing::BecomesATree
            | Doing::Copies
            | Doing::BringsBack
            | Doing::OnlyForThings,
            _,
        ) => (),
    }
}

fn for_the_group(stage: &mut impl Magic, working: Working, spell: Skill) {
    let Some(doing) = doing(spell) else { return };
    let working = Working { spell, ..working };
    let mut there = People::around(stage, working.caster);
    while let Some(who) = there.next(stage) {
        if stage.world().are_grouped(working.caster, who) {
            one(stage, working, doing, Some(who));
        }
    }
}

/// Whoever was in the room with somebody when they began, whoever came last first: `People` in
/// varfunc.h. What happens to one of them can make others run or end them, and can end whoever
/// began it.
pub(super) struct People {
    of: CharacterId,
    room: Option<RoomId>,
    left: std::vec::IntoIter<CharacterId>,
}

impl People {
    pub(super) fn around(stage: &impl Magic, of: CharacterId) -> People {
        let world = stage.world();
        let room = world.room_of(of);
        let there: Vec<_> = room
            .map(|room| world.people(room).collect())
            .unwrap_or_default();
        People {
            of,
            room,
            left: there.into_iter(),
        }
    }

    /// The next one who is still there. Nobody, once whoever began it is no longer in the game.
    pub(super) fn next(&mut self, stage: &impl Magic) -> Option<CharacterId> {
        stage.world().character(self.of)?;
        let room = self.room;
        self.left.find(|who| stage.world().room_of(*who) == room)
    }

    /// Whether somebody is there now.
    pub(super) fn has(&self, stage: &impl Magic, who: CharacterId) -> bool {
        self.room.is_some() && stage.world().room_of(who) == self.room
    }
}

/// For everybody in the room but gods and the caster's own group: `do_area_attack` in utility.c. It
/// ends with the caster: one whom it kills can take them along.
fn around(stage: &mut impl Magic, working: Working, doing: Doing) {
    let mut there = People::around(stage, working.caster);
    while let Some(who) = there.next(stage) {
        if !is_god(stage, who) && !stage.world().are_grouped(working.caster, who) {
            one(stage, working, doing, Some(who));
        }
    }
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

pub(crate) fn is_around(stage: &impl Magic, who: CharacterId, what: Around) -> bool {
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
        Around::Wilds => matches!(
            sector,
            Some(Sector::Field | Sector::Forest | Sector::Hills | Sector::Mountain)
        ),
        Around::Rain => matches!(stage.sky(), Sky::Raining | Sky::Lightning),
        Around::Daylight => !stage.is_night(),
        Around::Night => stage.is_night(),
        Around::OnFoot => world.mount(who).is_none(),
    }
}

/// Whoever has died or left the game. A spell of several blows ends with its caster.
pub(super) fn has_gone(stage: &impl Magic, who: CharacterId) -> bool {
    stage.world().character(who).is_none()
}

pub(super) fn level_of(world: &World, who: CharacterId) -> u8 {
    world.level_of(who)
}

/// Whoever is gone has none, and neither has any monster.
pub(super) fn classes_of(world: &World, who: CharacterId) -> Classes {
    world.classes_of(who).unwrap_or_default()
}

/// `IS_IMMORTAL`
pub(crate) fn is_god(stage: &impl Stage, who: CharacterId) -> bool {
    let character = stage.world().character(who);
    character.is_some_and(|character| is_immortal(character, &stage.world().rank(who)))
}

/// `IsUndead`: also a player in the shape of one.
pub(super) fn is_undead(world: &World, who: CharacterId) -> bool {
    let one = world.character(who);
    one.is_some_and(|one| one.traits().race == race::UNDEAD)
}

/// Whether somebody is under this spell: `affected_by_spell`.
pub(crate) fn is_under(world: &World, who: CharacterId, spell: Skill) -> bool {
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

/// Whoever does not fight yet turns on somebody.
pub(crate) fn turns_on(stage: &mut impl Magic, who: CharacterId, whom: CharacterId) {
    if stage.world().opponent(who).is_none() {
        stage.attacks(who, whom);
    }
}

/// Whether somebody saves themselves from this: `ImpSaveSpell`.
pub fn saves(stage: &mut impl Stage, who: CharacterId, saving: Saving, bonus: i32) -> bool {
    let saver = Saver::of(stage.world(), who);
    saver.is_none_or(|saver| saver.saves(saving, bonus, stage.random()))
}
