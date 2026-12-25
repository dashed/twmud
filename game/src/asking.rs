//! Questions about the world and its rules, which everybody gets the same answer to: `do_time`,
//! `do_weather`, `do_terrain`, `do_levels` and `do_spells` in `act.info.c`, and `do_commands` in
//! `act.other.c`.

use crate::calendar::Shown;
use crate::calendar::weather::{Sky, Weather};
use crate::class::Class;
use crate::commands::{Command, Groups, without_space};
use crate::sight::{View, is_player};
use crate::skills::{NOBODY, Skill, Targets};
use crate::spells::saving::{Saving, throw};
use crate::telling::{Connections, Line, Pages, Telling};
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, Kind};
use rules::experience;

/// For who is a monster, and wants to know what only players need.
const HOUND: &str = "You ain't nothin' but a hound-dog.\n\r";

/// The highest level of a mortal: `MAX_MORT`.
const HIGHEST: u8 = NOBODY - 1;

pub fn time(game: &mut impl Connections, who: CharacterId, clock: Shown) {
    game.tell(who, clock.to_string().as_bytes());
}

pub fn weather(game: &mut impl Connections, who: CharacterId, weather: Weather) {
    if !is_outside(game, who) {
        return game.tell(who, "You have no feeling about the weather at all.\n\r");
    }
    let sky = match weather.sky() {
        Sky::Cloudless => "cloudless",
        Sky::Cloudy => "cloudy",
        Sky::Raining => "rainy",
        Sky::Lightning => "lit by flashes of lightning",
    };
    let next = if weather.change() >= 0 {
        "you feel a warm wind from south"
    } else {
        "your foot tells you bad weather is due"
    };
    game.tell(who, &format!("The sky is {sky} and {next}.\n\r"));
}

fn is_outside(game: &impl View, who: CharacterId) -> bool {
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    room.is_some_and(|room| !room.flags.has(RoomFlags::INDOORS))
}

/// What the ground is like where they are.
pub fn terrain(game: &mut impl Connections, who: CharacterId) {
    let place = if is_outside(game, who) {
        "outdoor"
    } else {
        "indoor"
    };
    let world = game.world();
    let Some(room) = world.room_of(who).and_then(|room| world.room(room)) else {
        return;
    };
    let ground = match room.sector.known() {
        Some(Sector::Inside) => "inside",
        Some(Sector::City) => "city",
        Some(Sector::Field) => "field",
        Some(Sector::Forest) => "forest",
        Some(Sector::Hills) => "hills",
        Some(Sector::Mountain) => "mountain",
        Some(Sector::WaterSwim) => "water",
        Some(Sector::WaterNoSwim) => "river",
        Some(Sector::Air) => "air",
        Some(Sector::Underwater) => "underwater",
        Some(Sector::Desert) => "desert",
        Some(Sector::Sky) => "sky",
        None => {
            let text = format!("Illegal sector type in room {}", room.number());
            game.log(text.as_bytes());
            let text = "Ack! Please report this room to a god, it's undefined.\n\r";
            return game.tell(who, text);
        }
    };
    let text = format!("The terrain of this {place} area is {ground}.\n\r");
    game.tell(who, &text);
}

/// What each level of a class takes and gives. The first letter of the argument names the class.
pub fn levels(game: &mut impl Pages, who: CharacterId, argument: &[u8]) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    if is.kind() != Kind::Player {
        return game.tell(who, HOUND);
    }
    let numbers = game.world().numbers_of(who);
    let is_woman = numbers.is_some_and(|numbers| numbers.is_woman());
    let argument = without_space(argument);
    let Some(letter) = argument.first() else {
        return game.tell(who, "You must supply a class!\n\r");
    };
    let class = match letter.to_ascii_lowercase() {
        b'c' => Class::Cleric,
        b'w' => Class::Warrior,
        b'm' => Class::Mage,
        b't' => Class::Thief,
        // As in "knight": the other names with these letters came first.
        b'k' => Class::Paladin,
        b'd' => Class::Druid,
        b's' => Class::Psionicist,
        b'r' => Class::Ranger,
        b'h' => Class::Shifter,
        b'o' => Class::Monk,
        b'b' => Class::Bard,
        _ => {
            let text = [b"I don't recognize ", argument, b"\n\r"].concat();
            return game.tell(who, &text);
        }
    };
    let mut table =
        "\n\r[Level]    Exp   | Para | Rod  | Petr | Brth | Spll | Title \n\r".to_string();
    for level in 1..=HIGHEST {
        // The experience and the throws are those of the level before, which one leaves with it.
        let experience = experience::for_next(level - 1);
        table += &format!("[{level:2}] {experience:12}");
        for saving in Saving::ALL {
            table += &format!(" | {:2}", throw(class, level - 1, saving));
        }
        table += &format!(" | {}\n\r", class.title(level, is_woman));
    }
    game.page(who, table.as_bytes());
}

/// The commands that whoever asks can use, but for those of the gods, in the order in which a
/// short word finds them.
pub fn commands(game: &mut impl Pages, who: CharacterId) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    if is.kind() != Kind::Player {
        return;
    }
    let level = is.life().levels().learner().highest();
    let is_god = game.world().rank(who).trust.is_god();
    game.tell(who, "The following commands are available:\n\r\n\r");
    let mut list = String::new();
    let mut count = 0;
    for command in Command::all() {
        let needs = command.needs();
        if needs.group.is_some() || !is_god && level < needs.level {
            continue;
        }
        list += &format!("{:<13}", command.name());
        count += 1;
        if count % 6 == 0 {
            list += "\n\r";
        }
    }
    list += &format!("\n\rTotal number of commands on system: {count}\n\r");
    game.page(who, list.as_bytes());
}

/// The commands that a god may use beyond those: `wizhelp`.
pub fn gods_commands(game: &mut impl Pages, who: CharacterId) {
    let player = game.world().character(who).and_then(|is| is.player());
    let Some(player) = player else {
        return;
    };
    let groups = Groups(player.rank.god.commands.into());
    let title = "$CBThe following privileged commands are available:$CN\n\r";
    game.tell(who, Line::Colored(title.as_bytes()));
    let has = |command: &Command| command.needs().group.is_some_and(|group| groups.has(group));
    let mut list = String::new();
    for (count, command) in (1..).zip(Command::all().filter(has)) {
        list += &format!("{:<12}", command.name());
        if count % 5 == 0 {
            list += "\n\r";
        }
    }
    list += "\n\r";
    game.page(who, list.as_bytes());
}

/// The classes in the order of the list of [`spells`], each with its letter there.
const LETTERS: [(char, Class); Class::ALL.len()] = [
    ('M', Class::Mage),
    ('C', Class::Cleric),
    ('W', Class::Warrior),
    ('T', Class::Thief),
    ('K', Class::Paladin),
    ('D', Class::Druid),
    ('P', Class::Psionicist),
    ('R', Class::Ranger),
    ('H', Class::Shifter),
    ('O', Class::Monk),
    ('B', Class::Bard),
];

/// All spells, or all skills, by their names, with the level at which each class learns them.
pub fn spells(game: &mut impl Pages, who: CharacterId, skills: bool) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    if !is_player(is) {
        return game.tell(who, HOUND);
    }
    let is_god = game.world().rank(who).trust.is_god();
    let wanted = |skill: &&Skill| skill.terms().targets.has(Targets::SKILL) == skills;
    let mut all: Vec<Skill> = Skill::ALL.iter().filter(wanted).copied().collect();
    all.sort_by_key(|skill| skill.terms().name);
    let mut list = String::new();
    for (place, skill) in (1..).zip(all) {
        let terms = skill.terms();
        let least = |class| match terms.levels.of(class) {
            level @ ..=HIGHEST => level,
            _ => 0,
        };
        // What only monks learn is not for others to know.
        let others = Class::ALL.iter().filter(|class| **class != Class::Monk);
        if !is_god && others.copied().all(|class| least(class) == 0) {
            continue;
        }
        let number = if is_god { skill.number() } else { place };
        list += &format!("[{number:3}] {:<25}", terms.name);
        for (letter, class) in LETTERS {
            list += &format!(" {letter}:{:3}", least(class));
        }
        list += "\n\r";
    }
    list += "\n\r";
    game.page(who, list.as_bytes());
    let text = "\n\rFor a listing of spells/skills, type practice <class> or go to your guild.\n\r";
    game.tell(who, text);
}
