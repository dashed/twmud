//! What somebody asks about themselves: `do_score`, `do_gold`, `do_affect`, `do_attribute`,
//! `do_name` and `do_points` in `act.info.c`, and `do_title` in `act.other.c`.

use crate::calendar::{Played, Span, UnixTime};
use crate::class::{Class, Levels};
use crate::commands::without_space;
use crate::effects::race;
use crate::save::LongText;
use crate::sight::View;
use crate::skills::{Skill, Targets};
use crate::spells::saving::{Saving, best_throw};
use crate::telling::{Attention, Connections, Line, Stage, Telling};
use crate::world::flags::Worded;
use crate::world::live::CharacterId;
use crate::world::text::Text;

pub use score::score;

mod score;

/// Who may choose more of their name than others, by their trust.
const CREATOR: i32 = 2;
const GOD: i32 = 6;
const IMPLEMENTOR: i32 = 9;

/// The most letters of a name that somebody chooses.
const LONGEST_NAME: usize = 20;

/// What somebody is told, in the pieces in which the server tells it: whatever may have colors ends
/// with the color of the terminal.
#[derive(Default)]
struct Pieces(Vec<(bool, Vec<u8>)>);

impl Pieces {
    fn colored(&mut self, text: impl Into<Vec<u8>>) {
        self.0.push((true, text.into()));
    }

    fn plain(&mut self, text: impl Into<Vec<u8>>) {
        self.0.push((false, text.into()));
    }

    fn tell(&self, game: &mut impl Connections, who: CharacterId) {
        for (is_colored, text) in &self.0 {
            match is_colored {
                true => game.tell(who, Line::Colored(text)),
                false => game.tell(who, text),
            }
        }
    }
}

pub fn gold(game: &mut impl Connections, who: CharacterId) {
    let Some(money) = game.world().money(who) else {
        return;
    };
    let (hand, bank) = (money.in_hand(), money.in_bank());
    let text = format!("You carry $Cy{hand}$CN gold and have $Cy{bank}$CN in the bank.\n\r");
    game.tell(who, Line::Colored(text.as_bytes()));
}

/// The flags that they have, and each spell and skill that lasts, the newest first. One that
/// changes several things is there several times in a row, and is shown once.
pub fn affects(game: &mut impl Connections, who: CharacterId) {
    let world = game.world();
    let (Some(flags), Some(they)) = (world.flags_of(who), world.character(who)) else {
        return;
    };
    let mut pieces = Pieces::default();
    let sets = [
        (flags.affected.bits() != 0).then(|| flags.affected.names()),
        (flags.more.bits() != 0).then(|| flags.more.names()),
    ];
    let names: String = sets.into_iter().flatten().collect();
    if !names.is_empty() {
        pieces.colored("\n\r$CgAffects Summary:\n\r----------------\n\r");
        pieces.colored(names + "\n\r\n\r");
    }
    let effects = they.causes().effects().list();
    pieces.colored(match effects.is_empty() {
        true => "$CGYou have nothing affecting you at this time.$CN\n\r",
        false => "\n\r$CRAffecting Spells/Skills:\n\r------------------------$CN\n\r",
    });
    let mut before = 0;
    for (_, effect) in effects {
        if effect.of != before {
            let terms = Skill::from_number(effect.of.into()).map(Skill::terms);
            pieces.plain(match terms {
                Some(is) if is.targets.has(Targets::SKILL) => format!("Skill : '{}'\n\r", is.name),
                Some(is) => format!("Spell : '{}'\n\r", is.name),
                None => format!("Spell : 'Illegal Spell #{}'\n\r", effect.of),
            });
            before = effect.of;
        }
    }
    pieces.tell(game, who);
}

/// What they are like. The higher their level, the more they learn.
pub fn attributes(game: &mut impl Connections, who: CharacterId, now: UnixTime) {
    if let Some(pieces) = describe(game, who, now) {
        pieces.tell(game, who);
    }
}

fn describe(game: &impl View, who: CharacterId, now: UnixTime) -> Option<Pieces> {
    let world = game.world();
    let (they, numbers) = (world.character(who)?, world.numbers_of(who)?);
    let (levels, level) = (they.life().levels(), they.life().level());

    // A monster plays since it was made.
    let (since, before) = match they.player() {
        Some(player) => (player.account.logon, player.account.played),
        None => (they.causes().own().born, 0),
    };
    let played = Played::seconds(now.0.wrapping_sub(since).wrapping_add(before.into()));
    let age = Span::between(UnixTime(numbers.born), now);
    let mut pieces = Pieces::default();
    pieces.colored(format!(
        "$CWYou have been alive for$Cc {} days$CW and$Cc {} hours.$CN ",
        played.days, played.hours
    ));
    let birthday = match age.is_birthday() {
        true => "$CwIt's your birthday today. Happy Birthday!$CN\n\r",
        false => "",
    };
    pieces.colored(format!(
        "$CWYou are$Cc {} years$CW and$Cc {} months old.$CN\n\r{birthday}",
        age.years, age.months
    ));
    if !they.is_shape() {
        pieces.colored("$CWYou are of the$Cc ");
        pieces.colored(race::name(they.traits().race));
        pieces.colored(format!(
            " $CWrace, you are {}' {}\" tall, and you weigh {} lbs.$CN\n\r",
            numbers.height / 12,
            numbers.height % 12,
            numbers.weight
        ));
    }
    let abilities = world.abilities_of(who)?;
    if level > 17 {
        let strength = abilities.strength();
        let fights = [Class::Warrior, Class::Paladin, Class::Ranger];
        let set = world.classes_of(who)?.set;
        let strength = if strength == 18 && fights.iter().any(|class| set.has(*class)) {
            format!(" $Cr{strength}/{}", abilities.strength_percent())
        } else {
            format!("$Cb {strength}")
        };
        pieces.colored(format!(
            "You have{strength} STR, {} INT, {} WIS, {} DEX, {} CON, {} CHA.$CN\n\r",
            abilities.intelligence(),
            abilities.wisdom(),
            abilities.dexterity(),
            abilities.constitution(),
            abilities.charisma()
        ));
    }
    if level > 8 {
        let most = world.most_weight(who)?;
        pieces.plain(format!("You can carry a maximum of {most} lbs.\n\r"));
    }
    let weight = world.carried_weight(who);
    pieces.colored(format!(
        "You are carrying $Cy{weight} lbs$CN of equipment.\n\r"
    ));
    if level > 2 {
        alignment(they.traits().alignment, &mut pieces);
    }
    if level > 14 {
        pieces.plain(throws(&levels, &numbers.saving_throws));
    }
    if level > 19 {
        let is = world.flags_of(who)?.immunity;
        for (how, against) in [
            ("immune", is.immune),
            ("resistant", is.resistant),
            ("susceptible", is.susceptible),
        ] {
            pieces.plain(format!("You are {how} to:  {}.\n\r", against.names()));
        }
    }
    Some(pieces)
}

fn alignment(is: i32, pieces: &mut Pieces) {
    pieces.plain(format!("Your alignment is {is} (-1000 to 1000).\n\r"));
    match is {
        1000 => pieces.colored("$CwYou are the kindest person you know.$CN\n\r"),
        501..=999 => pieces.colored("You are a generous person.\n\r$CN\n\r"),
        -500..=-1 => pieces.plain("You are not nice.\n\r"),
        -999..=-501 => pieces.plain("You are an evil person.\n\r"),
        -1000 => pieces.colored("$CRYou are from the depths of hell!$CN\n\r"),
        _ => (),
    }
}

/// What they need for each saving throw.
fn throws(levels: &Levels, more: &[i16; 5]) -> String {
    let [paralysis, rod, petrification, breath, spell] =
        Saving::ALL.map(|saving| best_throw(levels, saving) + i32::from(more[saving as usize]));
    format!(
        "Apply to saving throws:  [{paralysis} against paralyzation]    [{rod} against rod]\n\r\
         -----------------------  [{petrification} against petrification]   \
         [{breath} against breath]\n\r\
         \x20                        [{spell} against spell]\n\r\n\r"
    )
}

/// How near they are to be a hero: `assign_hero_status` in hero.c.
pub fn points(game: &mut impl Connections, who: CharacterId, now: UnixTime) {
    if let Some(points) = hero_points(game, who, now) {
        let text = format!("You have {points} hero points\r\n");
        game.tell(who, Line::Colored(text.as_bytes()));
    }
}

fn hero_points(game: &impl View, who: CharacterId, now: UnixTime) -> Option<i32> {
    let world = game.world();
    let (they, numbers) = (world.character(who)?, world.numbers_of(who)?);
    let money = world.money(who)?;
    let rich = match u64::from(money.in_hand()) + u64::from(money.in_bank()) {
        gold @ ..600_000_000 => gold / 200_000_000,
        gold => 2 + gold / 500_000_000,
    };
    let rich = rich as i32;
    let given = they.player().map_or(0, |player| player.learned.hero);
    let behind = world.character(world.who_is(who))?;
    let since = match behind.player() {
        Some(player) => player.account.logon,
        None => behind.causes().own().born,
    };
    let days_away = (now.0.wrapping_sub(since) / (24 * 60 * 60)) as i32;
    let points = [
        i32::from(they.life().level()) / 8,
        they.traits().alignment / 100,
        i32::from(numbers.charisma) / 3,
        rich,
        given,
        -(days_away / 45),
    ];
    Some(points.into_iter().fold(0, i32::wrapping_add))
}

/// They choose what others read as their name, or read what it is. Their real name stays in it,
/// but for the highest gods: where they write `~N`, or else at its end.
pub fn name(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let trust = game.world().rank(who).trust;
    let Some(they) = game.world().character(who) else {
        return;
    };
    if they.player().is_none() {
        return game.tell(who, "You don't have a name to change bozo!\n\r");
    }
    let real = they.name();
    let wanted = without_space(argument);
    if wanted.is_empty() {
        let text = [
            b"Name: ",
            they.about().short_description.as_bytes(),
            b"\n\r",
        ]
        .concat();
        return game.tell(who, &text);
    }

    let mut chosen = Vec::new();
    let mut appended = false;
    if let Some(at) = wanted.windows(2).position(|two| two == b"~N") {
        let (before, after) = (&wanted[..at], &wanted[at + 2..]);
        let stands_alone = trust < CREATOR;
        chosen.extend_from_slice(before);
        if stands_alone && before.last().is_some_and(|last| *last != b' ') {
            chosen.push(b' ');
        }
        chosen.extend_from_slice(real);
        if stands_alone && after.first().is_some_and(|first| *first != b' ') {
            chosen.push(b' ');
        }
        chosen.extend_from_slice(after);
    } else {
        chosen.extend_from_slice(wanted);
        appended = trust < IMPLEMENTOR;
        if appended {
            chosen.push(b' ');
            chosen.extend_from_slice(real);
        }
    }
    if appended {
        game.tell(who, "Real Name appended to shown name\n\r");
    }
    if chosen.len() > LONGEST_NAME && trust < GOD {
        return game.tell(who, "Your name must be less than 20 chars long\n\r");
    }
    let text = [b"Name set to: '", &*chosen, b"'\n\r"].concat();
    if let Some(about) = game.world_mut().about_mut(who) {
        about.short_description = Text::from(chosen);
    }
    game.tell(who, &text);
}

/// The most letters of a title. The server says that it cuts the 79th, and keeps it.
const LONGEST_TITLE: usize = 79;

/// They choose what stands behind their name: `do_title`. A shape has no title, and with nothing behind the
/// word nothing happens.
pub fn title(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let is_player = game
        .world()
        .character(who)
        .is_some_and(|is| is.player().is_some());
    let mut wanted = without_space(argument);
    if !is_player || game.attention(who) == Attention::Away || wanted.is_empty() {
        return;
    }
    if wanted.len() >= LONGEST_TITLE {
        game.tell(who, "Line too long, truncated\n");
        wanted = &wanted[..LONGEST_TITLE];
    }
    let text = [b"Your title has been set to : <", wanted, b">\n\r"].concat();
    game.tell(who, Line::Colored(&text));
    game.world_mut().chooses_title(who, LongText::cut(wanted).0);
}
