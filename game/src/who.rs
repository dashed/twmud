//! Who plays: `do_who` in act.info.c, which serves `who` and `whozone`.

use std::io::Write;

use crate::commands::without_space;
use crate::find::unseen::real_names;
use crate::sight::{can_see, is_immortal};
use crate::telling::{Attention, Pages, Telling};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, Kind, STORE};

/// `MAX_TRUST`
const MAX_TRUST: i32 = 10;
/// `TRUST_GRGOD`
const TRUST_GRGOD: i32 = 7;

const NORMAL: &str = "\x1b[0m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const BRIGHT_RED: &str = "\x1b[31;1m";
const BRIGHT_GREEN: &str = "\x1b[32;1m";
const BRIGHT_BLUE: &str = "\x1b[34;1m";
const BRIGHT_MAGENTA: &str = "\x1b[35;1m";

/// What `who` needs besides telling.
pub trait Crowd: Pages {
    /// For how many hours of the game they have typed nothing: `specials.timer`.
    fn idle(&self, who: CharacterId) -> i32;
}

/// What somebody wants to know. Letters behind a `-` choose it, and all but one of them are for gods.
#[derive(Clone, Copy, Debug)]
struct Asks<'a> {
    /// A god has typed a `-`, and reads another list.
    as_god: bool,
    /// Only those in the same zone.
    here: bool,
    /// Only those of the same guild. For whoever is in none, those who are in none.
    guild: bool,
    /// Only those whose real name begins so.
    name: &'a [u8],
    /// Only those who are wanted, and for what.
    wanted: bool,
    gods: bool,
    mortals: bool,
    of_one_class: bool,
    of_many_classes: bool,
    /// Only those of any of these classes.
    classes: Option<u16>,
    /// Those who have their link, and those who have lost it.
    linked: bool,
    linkless: bool,
    shows: Shows,
}

/// What a god reads of each.
#[derive(Clone, Copy, Debug, Default)]
struct Shows {
    idle: bool,
    levels: bool,
    title: bool,
    energy: bool,
    abilities: bool,
    real_name: bool,
    flags: bool,
    builder: bool,
    trust: bool,
}

impl Asks<'static> {
    const ALL: Asks<'static> = Asks {
        as_god: false,
        here: false,
        guild: false,
        name: b"",
        wanted: false,
        gods: true,
        mortals: true,
        of_one_class: true,
        of_many_classes: true,
        classes: None,
        linked: true,
        linkless: false,
        shows: Shows {
            idle: false,
            levels: false,
            title: false,
            energy: false,
            abilities: false,
            real_name: false,
            flags: false,
            builder: false,
            trust: false,
        },
    };
}

/// Why the letters mean nothing.
struct NoSuchLetter;

impl<'a> Asks<'a> {
    /// `trust` is that of whoever asks. A mortal reads how it is done for each letter that is not for
    /// them, and then the list all the same.
    fn read(argument: &'a [u8], trust: i32) -> (Result<Asks<'a>, NoSuchLetter>, usize) {
        let mut asks: Asks<'a> = Asks::ALL;
        let mut argument = without_space(argument);
        let mut refused = 0;
        if let Some(behind) = argument.strip_prefix(b"-") {
            asks.as_god = trust != 0;
            let is_end = |byte: &u8| byte.is_ascii_whitespace() || *byte == b'\x0b';
            let end = behind.iter().position(is_end).unwrap_or(behind.len());
            let (letters, rest) = behind.split_at(end);
            argument = without_space(rest);
            // The first of two that belong together leaves only itself.
            let (mut some_count, mut some_kind) = (false, false);
            for letter in letters {
                match letter {
                    b'c' => asks.guild = true,
                    _ if !asks.as_god => refused += 1,
                    b'm' | b'n' => {
                        if !some_count {
                            (asks.of_one_class, asks.of_many_classes) = (false, false);
                        }
                        some_count = true;
                        asks.of_one_class |= *letter == b'n';
                        asks.of_many_classes |= *letter == b'm';
                    }
                    b'g' | b'o' => {
                        if !some_kind {
                            (asks.gods, asks.mortals) = (false, false);
                        }
                        some_kind = true;
                        asks.gods |= *letter == b'g';
                        asks.mortals |= *letter == b'o';
                    }
                    b'1'..=b'9' => {
                        *asks.classes.get_or_insert_default() |= 1 << (letter - b'1');
                    }
                    b'd' => (asks.linked, asks.linkless) = (false, true),
                    b'a' => (asks.linked, asks.linkless) = (true, true),
                    b'z' => asks.here = true,
                    b'w' => asks.wanted = true,
                    // Whose commands are logged: for a trust that nobody has.
                    b'$' => {}
                    _ => {
                        if !asks.shows.with(*letter, trust) {
                            return (Err(NoSuchLetter), refused);
                        }
                    }
                }
            }
        }
        match argument {
            b"god" | b"gods" => asks.mortals = false,
            b"wanted" => asks.wanted = true,
            name => asks.name = name,
        }
        (Ok(asks), refused)
    }
}

impl Shows {
    /// False if there is no such letter.
    fn with(&mut self, letter: u8, trust: i32) -> bool {
        match letter {
            b'i' => self.idle = true,
            b'l' => self.levels = true,
            b't' => self.title = true,
            b'h' => self.energy = true,
            b's' => self.abilities = true,
            b'r' => self.real_name = true,
            b'f' => self.flags = true,
            b'b' => self.builder = true,
            b'*' => self.trust = trust > TRUST_GRGOD,
            _ => return false,
        }
        true
    }
}

/// Somebody types `who` or, for those in their zone alone, `whozone`, and this behind it.
pub fn who(game: &mut impl Crowd, who: CharacterId, argument: &[u8], in_zone: bool) {
    let trust = game.world().rank(who).trust;
    let (asks, refused) = Asks::read(argument, trust);
    for _ in 0..refused {
        game.tell(who, "[-c] for a list of clan members online.");
    }
    let Ok(asks) = asks else {
        return explain(game, who, trust);
    };
    let here = (asks.here || in_zone).then(|| {
        let world = game.world();
        let room = world.room_of(who).and_then(|room| world.room(room));
        room.map_or(0, |room| room.zone.0)
    });
    if let Some(zone) = here {
        let zone = game.world().zones().get(usize::from(zone));
        let name = zone.map_or(&b""[..], |zone| zone.name.as_bytes());
        let text = [b"Zone Name: ", name, b"\n\r"].concat();
        game.tell(who, &text);
    }
    let found = Found::of(game, who, &asks, here);
    let text = match (asks.as_god, in_zone) {
        (true, _) => for_gods(game, &asks, &found),
        (false, true) => places(game, who, &asks, &found),
        (false, false) => for_all(game, who, &asks, &found),
    };
    game.page(who, &text);
}

fn explain(game: &mut impl Crowd, who: CharacterId, trust: i32) {
    game.tell(
        who,
        "[-]i=idle l=levels t=title h=hit/mana/move s=stats\n\r",
    );
    if trust > TRUST_GRGOD {
        game.tell(who, "[-]$=logall\n\r");
        game.tell(who, "[-]*=trust\n\r");
    }
    game.tell(who, "[-]r=real names b=builder\n");
    game.tell(who, "[-]d=linkdead g=God o=Mort a=dead&active\n\r");
    game.tell(who, "[-]m=multis only n=singles only\n\r");
    let classes = "[1]Ma [2]Cl [3]Wa [4]Th [5]Pa [6]Dr [7]Ps [8]Ra [9]Sh\n\r";
    game.tell(who, classes);
    game.tell(who, "--------\n\r");
}

/// Those who play, whoever shows them: the bodies in which they are.
struct Found {
    /// The ones to show, the last who has come first.
    listed: Vec<CharacterId>,
    /// How many there are of whom whoever asks may know, and how many of them have lost their link.
    count: usize,
    linkless: usize,
}

impl Found {
    fn of(game: &impl Crowd, who: CharacterId, asks: &Asks<'_>, here: Option<u16>) -> Found {
        let world = game.world();
        let guild = world.guild_of(who);
        let mut found = Found {
            listed: Vec::new(),
            count: 0,
            linkless: 0,
        };
        for (person, is) in world.characters() {
            let room = world.room_of(person).and_then(|room| world.room(room));
            // Whoever is in another shape is where that is, and not where their own body waits.
            let waits = room.is_some_and(|room| room.number() == STORE);
            if !is.is_player() && !is.is_shape() || waits {
                continue;
            }
            let rank = world.rank(person);
            if asks.guild && world.guild_of(person) != guild
                || here.is_some_and(|zone| room.is_none_or(|room| room.zone.0 != zone))
                || rank.trust != 0 && !can_see(game, who, person)
            {
                continue;
            }
            let has_link = game.attention(person) != Attention::Away;
            found.count += 1;
            found.linkless += usize::from(!has_link);
            let is_listed = match has_link {
                true => asks.linked,
                false => asks.linkless,
            };
            if is_listed && is_meant(game, asks, person) {
                found.listed.push(person);
            }
        }
        found
    }
}

/// Whether they are among those whom somebody asks for, by what they are and how they are called.
fn is_meant(game: &impl Crowd, asks: &Asks<'_>, person: CharacterId) -> bool {
    let world = game.world();
    let has = |flag| world.has_chosen(person, flag);
    let classes = world.classes_of(person).unwrap_or_default();
    let shows_as_god = world.rank(person).trust != 0 && !has(PlayerFlags::NOWIZ);
    let is_kind = match shows_as_god {
        true => asks.gods,
        false => asks.mortals,
    };
    let is_count = match classes.count() {
        1 => asks.of_one_class,
        _ => asks.of_many_classes,
    };
    let name = real_names(world, person);
    let is_named = |wanted: &[u8]| {
        let begins = name.get(..wanted.len());
        begins.is_some_and(|begins| begins.eq_ignore_ascii_case(wanted))
    };
    let is_wanted = [PlayerFlags::PKILLER, PlayerFlags::LOSER, PlayerFlags::THIEF];
    is_kind
        && is_count
        && classes.set.0 & asks.classes.unwrap_or(u16::MAX) != 0
        && is_named(asks.name)
        && (!asks.wanted || is_wanted.into_iter().any(has))
}

/// Each with their title and their guild. Gods come first, by what they do, and then the others by their
/// level.
fn for_all(game: &impl Crowd, who: CharacterId, asks: &Asks<'_>, found: &Found) -> Vec<u8> {
    let color = game.world().sees_colors(who);
    let mut list = Ranked::default();
    for person in &found.listed {
        let line = line(game, who, asks, *person);
        // A god without a position is counted, and stands nowhere.
        if let Some(place) = Place::of(game, *person) {
            list.add(place, place.shown(color), &line);
        }
    }
    list.with_ends(asks, found)
}

/// Where each of them is.
fn places(game: &impl Crowd, who: CharacterId, asks: &Asks<'_>, found: &Found) -> Vec<u8> {
    let world = game.world();
    let rank = world.rank(who);
    let is_god = world
        .character(who)
        .is_some_and(|is| is_immortal(is, &rank));
    let mut list = Ranked::default();
    for person in &found.listed {
        let shown = shown_name(game, *person);
        let name = match world.character(*person).map(|is| is.kind()) {
            Some(Kind::Monster(_)) => {
                let own = shown_name(game, world.who_is(*person));
                [shown, b" (", own, b")"].concat()
            }
            _ => shown.to_vec(),
        };
        let room = world.room_of(*person).and_then(|room| world.room(room));
        // They are in one: that of the zone that was asked for.
        let place = room.map_or(&b""[..], |room| room.name.as_bytes());
        let mut line = Vec::new();
        padded(&mut line, &name, if is_god { 32 } else { 40 });
        line.extend([b" - ", place].concat());
        if is_god {
            let number = room.map_or(-1, |room| room.number().0);
            let _ = write!(line, " [{number}]");
        }
        line.extend(b"\n\r");
        list.add(Place::Alike, String::new(), &line);
    }
    list.with_ends(asks, found)
}

/// Where somebody stands in the list: the later the higher, and of two that are equal the last one
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Level(u8),
    /// What a god does, and what stands for it.
    God(u8, &'static str),
    /// In a list in which all are equal.
    Alike,
}

/// `godtable` and `godlevel`: the bits of [`God::position`](savefile::record::God), the first that
/// counts at the top.
const OFFICES: [(u8, &str); 13] = [
    (0, "PMGR"),
    (1, "AMGR"),
    (2, "HBDR"),
    (3, "HQSR"),
    (10, "SCDR"),
    (4, "CODR"),
    (11, "DRGN"),
    (5, "BLDR"),
    (7, "QSTR"),
    (9, "WMSR"),
    (6, "AMBA"),
    (8, "HLPR"),
    (12, "ADMN"),
];
/// `NOPOSITION`
const NO_POSITION: u8 = 13;

impl Place {
    /// None for a god who has said that they have no position.
    fn of(game: &impl Crowd, person: CharacterId) -> Option<Place> {
        let world = game.world();
        let own = world.who_is(person);
        let is = world.character(own)?;
        let trust = world.rank(own).trust;
        if trust == 0 || world.has_chosen(own, PlayerFlags::NOWIZ) {
            return Some(Place::Level(is.life().level()));
        }
        let position = is.player().map_or(0, |player| player.rank.god.position);
        let has = |bit: u8| position >> bit & 1 != 0;
        let office = OFFICES.iter().zip(1..).find(|((bit, _), _)| has(*bit));
        match office {
            Some(((_, mark), before)) => {
                let below = OFFICES.len() as u8 + 1 - before;
                Some(Place::God(below, mark))
            }
            None if has(NO_POSITION) => None,
            None if trust == MAX_TRUST => Some(Place::God(OFFICES.len() as u8 + 1, "*IMP")),
            None => Some(Place::God(1, "ADMN")),
        }
    }

    fn shown(self, color: bool) -> String {
        let (shade, is) = match self {
            // The line for all of them has the same place, and nobody is told of a level of 0.
            Place::Level(0) | Place::Alike => return String::new(),
            Place::Level(level) => (CYAN, format!("{level:4}")),
            Place::God(_, mark) => (RED, mark.to_owned()),
        };
        match color {
            true => format!("{NORMAL}[{shade}{is}{NORMAL}] "),
            false => format!("[{is}] "),
        }
    }
}

#[derive(Default)]
struct Ranked(Vec<(Place, Vec<u8>)>);

impl Ranked {
    fn add(&mut self, place: Place, mark: String, line: &[u8]) {
        let before = |(other, _): &(Place, _)| *other > place;
        let at = self.0.partition_point(before);
        let line = [mark.as_bytes(), line].concat();
        self.0.insert(at, (place, line));
    }

    fn with_ends(mut self, asks: &Asks<'_>, found: &Found) -> Vec<u8> {
        let kind = if asks.mortals { "players" } else { "heroes" };
        let count = found.listed.len();
        let total = format!("\n\rTotal visible {kind}: {count}\n\r\n\r");
        self.add(Place::Level(0), String::new(), total.as_bytes());
        let head = "Players\n\r------------------------------------\n\r";
        let mut text = head.as_bytes().to_vec();
        self.0.iter().for_each(|(_, line)| text.extend(line));
        text
    }
}

/// `GET_NAME`: what others read of this body.
fn shown_name(game: &impl Crowd, body: CharacterId) -> &[u8] {
    let is = game.world().character(body);
    is.map_or(b"", |is| is.about().short_description.as_bytes())
}

fn line(game: &impl Crowd, who: CharacterId, asks: &Asks<'_>, person: CharacterId) -> Vec<u8> {
    let world = game.world();
    let (color, by_god) = (world.sees_colors(who), world.rank(who).trust != 0);
    let own = world.who_is(person);
    let paint = |shade: &'static str| if color { shade } else { "" };
    let mut line = Vec::new();
    let mut add = |parts: &[&[u8]]| parts.iter().for_each(|part| line.extend_from_slice(part));

    let (yellow, normal) = (paint(YELLOW), paint(NORMAL));
    add(&[yellow.as_bytes(), shown_name(game, own), normal.as_bytes()]);
    add(&[b" ", world.title_of(own)]);
    if let Some(guild) = world.guild_of(own) {
        let is_hidden = world.rank(own).trust != 0 && !by_god;
        // Only whoever sees colors reads who may be attacked.
        let agrees = color && !is_hidden && world.has_agreed(own);
        let name = match is_hidden {
            true => b"IMMORTAL",
            false => world.name_of_guild(guild),
        };
        let (red, green) = (paint(RED), paint(BRIGHT_GREEN));
        add(&[b" ", red.as_bytes(), b"[", green.as_bytes()]);
        add(&[if agrees { b"*" } else { b"" }, name]);
        add(&[normal.as_bytes(), red.as_bytes(), b"]", normal.as_bytes()]);
    }
    let unseen_below = world.unseen_below(person);
    if by_god && unseen_below > 0 {
        add(&[format!(" (I: {unseen_below:2})").as_bytes()]);
    }
    if by_god || asks.wanted {
        let crimes = [
            (PlayerFlags::LOSER, BRIGHT_RED, "(OPEN)"),
            (PlayerFlags::PKILLER, BRIGHT_MAGENTA, "(PKILLER)"),
            (PlayerFlags::THIEF, BRIGHT_BLUE, "(THIEF)"),
        ];
        for (crime, shade, mark) in crimes {
            if world.has_chosen(person, crime) {
                add(&[format!(" {}{mark}{normal}", paint(shade)).as_bytes()]);
            }
        }
    }
    if world.has_chosen(own, PlayerFlags::AFK) {
        add(&[b" (AFK)"]);
    }
    if by_god && world.has_chosen(person, PlayerFlags::SHOW_DAM) {
        add(&[b" $CR(SD)$CN"]);
    }
    if game.attention(own) == Attention::Writes {
        add(&[b" (WRITING)"]);
    }
    add(&[b"\n\r"]);
    line
}

/// What a god has asked for, of each.
fn for_gods(game: &impl Crowd, asks: &Asks<'_>, found: &Found) -> Vec<u8> {
    let head = "Players [God Version -? for help]\n\r---------\n\r";
    let mut text = head.as_bytes().to_vec();
    for person in &found.listed {
        let is_god = game.world().rank(game.world().who_is(*person)).trust != 0;
        // How much somebody is trusted is told of gods alone, who then stand in one line.
        if !asks.shows.trust || is_god {
            text.extend(told(game, asks.shows, *person));
        }
    }
    let (count, linkless) = (found.count, found.linkless);
    let part = match count {
        0 => 0.0,
        _ => linkless as f64 / count as f64 * 100.0,
    };
    let _ = write!(
        text,
        "\n\rTotal players / Link dead [{count}/{linkless}] ({part:2.0}%)"
    );
    if !found.listed.is_empty() {
        let _ = write!(text, " Number Listed: {}", found.listed.len());
    }
    text.extend(b"\n\r");
    text
}

fn told(game: &impl Crowd, shows: Shows, person: CharacterId) -> Vec<u8> {
    let world = game.world();
    let own = world.who_is(person);
    let mut line = Vec::new();
    let name = match shows.real_name {
        true => real_names(world, person),
        false => shown_name(game, own),
    };
    padded(&mut line, name, 14);
    line.push(b' ');
    if shows.idle {
        let _ = write!(line, "Idle: {:3} ", game.idle(person));
    }
    let is = world.character(person);
    if shows.levels {
        let levels = is.map_or_else(Default::default, |is| is.life().levels().0);
        let levels = levels.map(|level| format!("{level:2}"));
        let _ = write!(line, "Level:[{}] ", levels.join("/"));
    }
    if let Some(is) = is.filter(|_| shows.energy) {
        let (hit_points, energy) = (is.life().hit_points(), is.energy());
        let (mana, movement) = (energy.mana(), energy.movement());
        let _ = write!(
            line,
            "Hit:[{hit_points:3}] Mana:[{mana:3}] Move:[{movement:3}] "
        );
    }
    if let Some(has) = world.abilities_of(person).filter(|_| shows.abilities) {
        let _ = write!(
            line,
            "[S:{:2} I:{:2} W:{:2} C:{:2} D:{:2} CH: {:2}] ",
            has.strength(),
            has.intelligence(),
            has.wisdom(),
            has.constitution(),
            has.dexterity(),
            has.charisma()
        );
    }
    if shows.title {
        line.push(b' ');
        line.extend(world.title_of(own));
    }
    let unseen_below = world.unseen_below(own);
    if shows.flags {
        if unseen_below > 0 {
            let _ = write!(line, "(I: {unseen_below:2}) ");
        }
        if world.has_chosen(own, PlayerFlags::AFK) {
            line.extend(b"(AFK) ");
        }
        if game.attention(own) == Attention::Writes {
            line.extend(b"(WRITING) ");
        }
    }
    if shows.builder && world.has_chosen(own, PlayerFlags::BUILDER) {
        line.extend(b"(BLDR) ");
    }
    if shows.trust {
        let trust = world.rank(own).trust;
        let _ = write!(line, " (T: {trust:2} I: {unseen_below:2})");
    }
    line.extend(b"\n\r");
    line
}

/// In a column that has so many letters at least.
fn padded(line: &mut Vec<u8>, word: &[u8], width: usize) {
    line.extend(word);
    line.resize(line.len() + width.saturating_sub(word.len()), b' ');
}
