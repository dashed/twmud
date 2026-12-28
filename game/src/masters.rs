//! Guild masters raise whoever has learned enough and teach the skills of their class: `GuildMaster`,
//! `GainLevel` and `ShowPracs` in spec_mobs.c. Whoever is with none can see what they know of a class:
//! `do_practice` in act.other.c.
//!
//! What a level costs is up to [`Progress`](rules::progress::Progress), and what a lesson brings and takes
//! to [`lesson`].

use rules::experience::HIGHEST_MORTAL;
use rules::progress::CannotRise;

use crate::class::{Class, Classes};
use crate::commands::{CommandNumber, whole};
use crate::monsters::procedures::{self, Compiled};
use crate::newcomers::Parts;
use crate::presence;
use crate::sight::is_immortal;
use crate::skills::{Asked, Known, NoLesson, Skill, Targets, lesson};
use crate::sounds::is_deaf;
use crate::telling::{Connections, Line, Telling};
use crate::world::live::{CharacterId, World};
use crate::world::number::RoomNumber;

const GAIN: CommandNumber = CommandNumber(243);
const PRACTICE: [CommandNumber; 2] = [CommandNumber(164), CommandNumber(170)];

/// Whoever rises above this level is no beginner any more, and has their home [here](GROWN_UP) from then on,
/// if it was where all begin.
const LAST_OF_A_BEGINNER: u8 = 10;
const GROWN_UP: RoomNumber = RoomNumber(7);

/// Somebody who teaches a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Master {
    who: CharacterId,
    class: Class,
}

impl Master {
    /// None if this one is no guild master.
    pub fn of(world: &World, who: CharacterId) -> Option<Master> {
        let class = teaches_class(procedures::of(world, who)?)?;
        Some(Master { who, class })
    }
}

fn teaches_class(by: Compiled) -> Option<Class> {
    Some(match by {
        Compiled::MageGuildmasters => Class::Mage,
        Compiled::ClericGuildmasters => Class::Cleric,
        Compiled::ThiefGuildmasters => Class::Thief,
        Compiled::WarriorGuildmasters => Class::Warrior,
        Compiled::PaladinGuildmasters => Class::Paladin,
        Compiled::DruidGuildmasters => Class::Druid,
        Compiled::PsiGuildmasters => Class::Psionicist,
        Compiled::RangerGuildmasters => Class::Ranger,
        Compiled::ShifterGuildmasters => Class::Shifter,
        Compiled::MonkGuildmasters => Class::Monk,
        Compiled::BardGuildmasters => Class::Bard,
        _ => return None,
    })
}

/// The level in the class they teach, or the highest of their other classes.
/// Exactly level 50 lets them teach everybody.
fn teaches_up_to(class: Class, is: Classes) -> u8 {
    let level = match is.set.has(class) {
        true => is.levels.of(class),
        false => is.levels.learner().highest(),
    };
    match level {
        50 => 200,
        level => level,
    }
}

/// Somebody has typed a command where a guild master is, and this behind it. Whether that was for the
/// master, who minds only their own class and no god.
pub fn command(
    game: &mut impl presence::Scene,
    master: Master,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if command != GAIN && !PRACTICE.contains(&command) || !minds(game, master, who) {
        return false;
    }
    let teacher = game.world().classes_of(master.who).unwrap_or_default();
    let up_to = teaches_up_to(master.class, teacher);
    match whole(argument) {
        _ if command == GAIN => raises(game, master.class, who, up_to),
        b"" => shows(game, who, master.class, up_to),
        skill => teaches(game, master.class, who, up_to, skill),
    }
    true
}

fn minds(game: &impl presence::Scene, master: Master, who: CharacterId) -> bool {
    let world = game.world();
    let is_god = |is| is_immortal(is, &world.rank(who));
    world.character(who).is_some_and(|is| !is_god(is))
        && !is_deaf(world, who)
        && world.can_know(who)
        && world.has_class(who, master.class)
}

/// They pay for a level with what they have learned, and everybody hears of it.
fn raises(game: &mut impl presence::Scene, class: Class, who: CharacterId, up_to: u8) {
    let levels = game.world().classes_of(who).unwrap_or_default().levels;
    if levels.of(class) > up_to {
        return game.tell(who, "I cannot train you.\n\r");
    }
    let Parts { world, random, .. } = game.parts();
    let level = match world.earns_a_level(who, class, random) {
        Some(Ok(level)) => level,
        Some(Err(CannotRise::TooLittle)) => {
            return game.tell(who, "You haven't got enough experience!\n\r");
        }
        Some(Err(CannotRise::Highest)) => {
            let text = "Sorry but you have advanced to far for me to train you any further.\n\r";
            return game.tell(who, text);
        }
        None => {
            let text = "Perhaps you should return to your original form first.\n\r";
            return game.tell(who, text);
        }
    };
    game.tell(who, "You raise a level\n\r");
    presence::tells_of_a_level(game, who, level);
    let world = game.world_mut();
    if level > LAST_OF_A_BEGINNER && world.home_of(who) == Some(RoomNumber::PHOENIX) {
        world.has_a_home(who, GROWN_UP.0 as i32);
    }
}

fn teaches(
    game: &mut impl presence::Scene,
    class: Class,
    who: CharacterId,
    up_to: u8,
    skill: &[u8],
) {
    let world = game.world();
    let own = world.character(who).and_then(|is| is.player());
    let (Some(own), Some(is), Some(abilities)) =
        (own, world.classes_of(who), world.abilities_of(who))
    else {
        return game.tell(who, "I don't teach monsters.\n\r");
    };
    let taught = Skill::named(skill)
        .ok_or(NoLesson::Unknown)
        .and_then(|skill| {
            let terms = skill.terms();
            let lesson = lesson(&Asked {
                least: terms.levels.of(class),
                for_pure: terms.targets.has(Targets::PURE_CLASS),
                most: skill.most(),
                master: up_to,
                level: is.levels.of(class),
                is_pure: is.is_pure(),
                practices: own.learned.practices,
                known: world.learned_of(who, skill),
                intelligence: abilities.intelligence(),
            })?;
            Ok((skill, lesson))
        });
    let (skill, lesson) = match taught {
        Ok(taught) => taught,
        Err(why) => return game.tell(who, why.text()),
    };
    game.tell(who, "You practice a while...\n\r");
    let known = lesson.known();
    game.world_mut().has_a_lesson(who, skill, lesson);
    if known.0 == skill.most() {
        game.tell(who, "You are now learned in this area.\n\r");
    }
}

/// The statue of Rick sells one more practice for experience.
/// It listens to buy and list, even where nobody can speak.
pub fn statue(
    game: &mut impl crate::telling::Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    use crate::commands::begins;
    use crate::shops::{BUY, LIST};
    use crate::world::live::life::Practice;

    if !matches!(command, BUY | LIST) {
        return false;
    }
    let world = game.world();
    let Some(is) = world.character(who) else {
        return false;
    };
    let text = if is.player().is_none() {
        "Try returning to your original form first.\n\r"
    } else if is_immortal(is, &world.rank(who)) {
        "You are a god, I cannot help you.\n\r"
    } else if command == LIST {
        let offer = format!(
            "I can show you methods with which you can expand your learning capacity.  For a mere {} million experience points I can help you in this area.\n\r",
            Practice::MILLIONS
        );
        game.tell(who, &offer);
        return true;
    } else if !begins(whole(argument), b"practices") {
        "I can only sell practices."
    } else {
        match game.world_mut().buys_practice(who) {
            Some(Practice::TooLittle) => "You cannot afford my services.",
            Some(Practice::EnoughAlready) => {
                "You already have quite a few practices.  Come back when you have less."
            }
            Some(Practice::Bought) => {
                "Thank you for the experience.  You now have an extra practice. Use it well."
            }
            None => return false,
        }
    };
    game.tell(who, text);
    true
}

/// What they know of a class that they name, wherever they are.
pub fn practice(game: &mut impl Connections, who: CharacterId, argument: &[u8]) {
    let class = whole(argument).first().copied().and_then(Class::by_letter);
    let Some(class) = class else {
        let text = "Which class? Try <m|c|w|t|k|d|s|r|h|o|b>\n\r";
        return game.tell(who, text);
    };
    let levels = game.world().classes_of(who).unwrap_or_default().levels;
    match levels.of(class) {
        0 => game.tell(who, "You do not have that class."),
        _ => shows(game, who, class, HIGHEST_MORTAL),
    }
}

/// How well they know what this class can learn up to their level and to this one: first the skills, then the
/// spells.
fn shows(game: &mut impl Connections, who: CharacterId, class: Class, up_to: u8) {
    let world = game.world();
    let (Some(character), Some(is)) = (world.character(who), world.classes_of(who)) else {
        return;
    };
    if !world.can_know(who) {
        return game.tell(who, "You don't have any skills/spells!\n\r");
    }
    let practices = character.player().map_or(0, |own| own.learned.practices);
    let up_to = up_to.min(is.levels.of(class));
    let least = |skill: &Skill| skill.terms().levels.of(class);
    let can_learn = |skill: &&Skill| {
        let is_open = !skill.terms().targets.has(Targets::PURE_CLASS) || is.is_pure();
        is_open && least(skill) <= up_to
    };
    let mut all: Vec<Skill> = Skill::ALL.iter().filter(can_learn).copied().collect();
    all.sort_by_key(least);
    let is_skill = |skill: &Skill| skill.terms().targets.has(Targets::SKILL);
    let (skills, spells): (Vec<Skill>, Vec<Skill>) = all.into_iter().partition(is_skill);
    let now = world.skills_of(who);
    let line = |skill: &Skill| {
        let known = now.as_ref().map_or(0, |all| all.percent(*skill));
        let (least, name, stars) = (least(skill), skill.terms().name, Known(known).stars());
        format!("[{least:<3}]   $Cy{name:<25}$CN {stars}\n\r")
    };
    let list = |what: &str, all: &[Skill]| match all {
        [] => String::new(),
        all => {
            let lines: String = all.iter().map(line).collect();
            format!("You can practice the following {what}:\n\r{lines}")
        }
    };
    let begins = format!("You have got {practices} practice sessions left.\n\r");
    let skills = match list("skills", &skills) {
        none if none.is_empty() => none,
        some => some + "\n\r",
    };
    let songs = if class == Class::Bard {
        "songs"
    } else {
        "spells"
    };
    let text = [begins, skills, list(songs, &spells)].concat();
    game.tell(who, Line::Colored(text.as_bytes()));
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::class::{ClassSet, Levels};

    /// smart_mobs.c supplies the indices from structs.h to GuildMaster in
    /// spec_mobs.c. Even a master whose own class differs can teach.
    #[kani::proof]
    #[kani::unwind(12)]
    fn each_master_teaches_their_class_to_the_right_level() {
        use Compiled::*;
        const AT_LEVEL_INDEX: [Compiled; 11] = [
            MageGuildmasters,
            ClericGuildmasters,
            WarriorGuildmasters,
            ThiefGuildmasters,
            PaladinGuildmasters,
            DruidGuildmasters,
            PsiGuildmasters,
            RangerGuildmasters,
            ShifterGuildmasters,
            MonkGuildmasters,
            BardGuildmasters,
        ];
        let which: usize = kani::any();
        kani::assume(which < Compiled::ALL.len());
        let by = Compiled::ALL[which];
        let index = AT_LEVEL_INDEX.iter().position(|master| *master == by);
        let class = teaches_class(by);
        assert_eq!(class.map(|c| c as usize), index);
        kani::cover!(class.is_none());
        let Some(class) = class else { return };
        let index = index.unwrap();
        let levels: [u8; 11] = kani::any();
        let set: u16 = kani::any();
        let own = set & (1 << index) != 0;
        let level = if own {
            levels[index]
        } else {
            *levels.iter().max().unwrap()
        };
        let teacher = Classes {
            set: ClassSet(set),
            levels: Levels(levels),
        };
        let top = teaches_up_to(class, teacher);
        assert_eq!(top, if level == 50 { 200 } else { level });
        kani::cover!(own && top == 49);
        kani::cover!(!own && level == 50 && top == 200);
        kani::cover!(own && level == 50 && levels[10] > 50);
        kani::cover!(by == BardGuildmasters && top == 51);
    }
}
