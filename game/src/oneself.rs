//! What somebody asks about themselves: `do_score`, `do_gold`, `do_affect`, `do_attribute`,
//! `do_name` and `do_points` in `act.info.c`, and `do_title` in `act.other.c`.

use crate::calendar::{Clock, Played, Span, UnixTime};
use crate::class::{Class, Levels};
use crate::commands::whole;
use crate::effects::{Effects, race};
use crate::fame::{Merits, lost_by_absence};
use crate::save::LongText;
use crate::sight::View;
use crate::skills::{Skill, Targets};
use crate::spells::saving::{Saving, best_throw};
use crate::telling::{Attention, Connections, Line, Stage, Telling};
use crate::world::flags::Worded;
use crate::world::live::CharacterId;
use crate::world::text::Text;
use crate::world::trust;

pub use magic::{leeches, songs, spells};
pub use score::score;
pub(crate) use score::score_for;

mod magic;
mod score;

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
    affects_for(game, who, who);
}

/// The same flag words and active spell list for `affects` and the player's
/// own display. A single spell can change several things in succession.
pub(crate) struct Affects<'a> {
    pub words: String,
    effects: &'a Effects,
}

impl Affects<'_> {
    pub fn listed(&self) -> impl Iterator<Item = NamedEffect> {
        let mut listing = self.effects.listing();
        std::iter::from_fn(move || listing.take()).map(NamedEffect::of)
    }
}

/// All a player learns about one entry. The command and the character
/// panel need no access to the cause, its strength or its remaining time.
pub(crate) enum NamedEffect {
    Skill(String),
    Spell(String),
}

impl NamedEffect {
    fn of(number: i16) -> Self {
        let skill = Skill::from_number(number.into());
        let name = Skill::name_of(number.into());
        if skill.is_some_and(|is| is.terms().targets.has(Targets::SKILL)) {
            Self::Skill(name)
        } else {
            Self::Spell(name)
        }
    }

    fn line(self) -> String {
        match self {
            Self::Skill(name) => format!("Skill : '{name}'\n\r"),
            Self::Spell(name) => format!("Spell : '{name}'\n\r"),
        }
    }
}

pub(crate) fn affecting(view: &impl View, who: CharacterId) -> Option<Affects<'_>> {
    let world = view.world();
    let flags = world.flags_of(who)?;
    let sets = [
        (flags.affected.bits() != 0).then(|| flags.affected.names()),
        (flags.more.bits() != 0).then(|| flags.more.names()),
    ];
    Some(Affects {
        words: sets.into_iter().flatten().collect(),
        effects: world.character(who)?.causes().effects(),
    })
}

pub(crate) fn affects_for(game: &mut impl Connections, who: CharacterId, reader: CharacterId) {
    let Some(summary) = affecting(game, who) else {
        return;
    };
    let mut pieces = Pieces::default();
    if !summary.words.is_empty() {
        pieces.colored("\n\r$CgAffects Summary:\n\r----------------\n\r");
        pieces.colored(format!("{}\n\r\n\r", summary.words));
    }
    pieces.colored(match summary.effects.list().is_empty() {
        true => "$CGYou have nothing affecting you at this time.$CN\n\r",
        false => "\n\r$CRAffecting Spells/Skills:\n\r------------------------$CN\n\r",
    });
    for effect in summary.listed() {
        pieces.plain(effect.line());
    }
    pieces.tell(game, reader);
}

/// The line for what somebody is under, by its number.
pub(crate) fn name_of_effect(of: i16) -> String {
    NamedEffect::of(of).line()
}

/// What they are like. The higher their level, the more they learn.
pub fn attributes(game: &mut (impl Connections + Clock), who: CharacterId) {
    attributes_for(game, who, who);
}

pub(crate) fn attributes_for(
    game: &mut (impl Connections + Clock),
    who: CharacterId,
    reader: CharacterId,
) {
    if let Some(pieces) = describe(game, who, reader, game.now()) {
        pieces.tell(game, reader);
    }
}

fn describe(
    game: &impl View,
    who: CharacterId,
    reader: CharacterId,
    now: UnixTime,
) -> Option<Pieces> {
    let world = game.world();
    let (they, numbers) = (world.character(who)?, world.numbers_of(who)?);
    // show_attr reveals more to an experienced reader. The throws are the subject's.
    let level = world.character(reader)?.life().level();
    let levels = they.life().levels();

    let played = Played::seconds(they.plays().seconds(now));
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
pub fn points(game: &mut (impl Connections + Clock), who: CharacterId) {
    if let Some(points) = hero_points(game, who, game.now()) {
        let text = format!("You have {points} hero points\r\n");
        game.tell(who, Line::Colored(text.as_bytes()));
    }
}

fn hero_points(game: &impl View, who: CharacterId, now: UnixTime) -> Option<i32> {
    let world = game.world();
    let (they, numbers) = (world.character(who)?, world.numbers_of(who)?);
    let money = world.money(who)?;
    let given = they.player().map_or(0, |player| player.learned.hero);
    let behind = world.character(world.who_is(who))?;
    let since = behind.plays().since.0;
    let merits = Merits {
        level: they.life().level(),
        alignment: they.traits().alignment,
        charisma: numbers.charisma.into(),
        gold: i64::from(money.in_hand()) + i64::from(money.in_bank()),
        given,
    };
    let lost = lost_by_absence(now, since);
    Some(merits.points().wrapping_sub(lost))
}

/// They choose what others read as their name, or read what it is. Their real name stays in it,
/// but for the highest gods: where they write `~N`, or else at its end.
pub fn name(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let own_trust = game.world().rank(who).trust;
    let Some(they) = game.world().character(who) else {
        return;
    };
    if they.player().is_none() {
        return game.tell(who, "You don't have a name to change bozo!\n\r");
    }
    let real = they.name();
    let wanted = whole(argument);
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
        let stands_alone = own_trust < trust::CREATOR;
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
        appended = own_trust < trust::IMPLEMENTOR;
        if appended {
            chosen.push(b' ');
            chosen.extend_from_slice(real);
        }
    }
    if appended {
        game.tell(who, "Real Name appended to shown name\n\r");
    }
    if chosen.len() > LONGEST_NAME && own_trust < trust::GOD {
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
    let mut wanted = whole(argument);
    if !is_player || game.attention(who) == Attention::Away || wanted.is_empty() {
        return;
    }
    if wanted.len() >= LONGEST_TITLE {
        game.tell(who, "Line too long, truncated\n");
        wanted = &wanted[..LONGEST_TITLE];
    }
    let text = [b"Your title has been set to : <", wanted, b">\n\r"].concat();
    game.tell(who, Line::Colored(&text));
    game.world_mut()
        .chooses_title(who, Some(LongText::cut(wanted).0));
}
