//! Who is known: the lists of heroes and gods. `hero.c`, as patch 0347 has it.
//!
//! The lists say what the save of everybody has, and nothing is kept for them but that. Whatever
//! somebody gains counts as soon as they are saved, and the days that a hero stays away count without
//! any save. [`player::away`](crate::player::away) says what is in the saves, and nobody else does.

use std::cmp::Reverse;
use std::fmt::Write;

use crate::calendar::{Clock, UnixTime};
use crate::class::{Class, ClassSet, Levels};
use crate::effects::race;
use crate::find::unseen::real_names;
use crate::sight::is_immortal;
use crate::telling::Pages;
use crate::world::flags::Worded;
use crate::world::live::{CharacterId, Known, Renown, World};
use rules::blows::LAST_OF_MORTALS;

/// `MAX_HEROES`
const HEROES: usize = 20;
/// The lists of gods are as wide as a screen, and that of the heroes is half as wide.
const WIDE: usize = 78;
const NARROW: usize = 41;

/// What makes a hero, but for the days away.
#[derive(Clone, Copy, Debug)]
pub struct Merits {
    pub level: u8,
    pub alignment: i32,
    pub charisma: i32,
    /// In the hand and in the bank.
    pub gold: i64,
    /// What a vote has given them.
    pub given: i32,
}

impl Merits {
    /// `assign_hero_status`
    pub fn points(&self) -> i32 {
        // Gold alone makes nobody a great hero.
        let rich = match self.gold.max(1) {
            gold @ ..600_000_000 => gold / 200_000_000,
            gold => 2 + gold / 500_000_000,
        };
        let points = [
            i32::from(self.level) / 8,
            self.alignment / 100,
            self.charisma / 3,
            rich as i32,
            self.given,
        ];
        points.into_iter().fold(0, i32::wrapping_add)
    }
}

/// Whoever stays away is forgotten by and by, and makes room for others.
pub fn lost_by_absence(now: UnixTime, since: i64) -> i32 {
    days(now, since) / 45
}

fn days(now: UnixTime, since: i64) -> i32 {
    (now.0.wrapping_sub(since) / (24 * 60 * 60)) as i32
}

/// What a list says of somebody who is no god: nothing for whoever is no hero.
fn points(one: &Renown, now: UnixTime) -> Option<i32> {
    let level = one.levels.learner().highest();
    let merits = Merits {
        level,
        alignment: one.alignment,
        charisma: one.charisma,
        gold: one.gold,
        given: one.given,
    };
    let left = merits
        .points()
        .wrapping_sub(lost_by_absence(now, one.logon));
    (!is_god(one) && level <= LAST_OF_MORTALS && left > 0).then_some(left)
}

fn is_god(one: &Renown) -> bool {
    one.trust > 0 || one.position > 0
}

/// The best first, with their points, and of those who are equal the first by name.
fn best(known: &Known, now: UnixTime) -> Vec<(i32, &Renown)> {
    let with_points = |one| Some((points(one, now)?, one));
    let mut heroes: Vec<_> = known.all().filter_map(with_points).collect();
    heroes.sort_by_key(|(points, _)| Reverse(*points));
    heroes.truncate(HEROES);
    heroes
}

/// Whether they lead the list of heroes, whatever they have gained since their last save: `is_top_hero`.
pub fn is_the_first_hero(world: &World, who: CharacterId, now: UnixTime) -> bool {
    let first = best(world.known(), now).into_iter().next();
    first.is_some_and(|(_, hero)| hero.name.eq_ignore_ascii_case(real_names(world, who)))
}

/// As in "Mage/Thief".
fn classes(levels: &Levels) -> String {
    let words = ClassSet::words(0);
    let has = |class: &&Class| levels.of(**class) > 0;
    let classes = Class::ALL.iter().filter(has);
    let names: Vec<_> = classes.map(|class| words[*class as usize]).collect();
    names.join("/")
}

#[derive(Default)]
struct List(Vec<u8>);

impl List {
    fn line(&mut self, line: &[u8]) {
        self.0.extend(line);
        self.0.extend(b"\n\r");
    }

    /// The end of the line counts for how long it is.
    fn centered(&mut self, line: &[u8], width: usize) {
        let left = width.saturating_sub(line.len() + 2) / 2;
        self.0.extend(std::iter::repeat_n(b' ', left));
        self.line(line);
    }

    /// The name of each of them, in a line of its own. Says how many they are.
    fn names<'a>(&mut self, all: impl Iterator<Item = &'a Renown>) -> usize {
        all.map(|one| self.centered(&one.name, WIDE)).count()
    }
}

/// `herolist`: the best of those who are no gods. Gods also read how long each of them is away.
pub fn heroes(game: &mut (impl Pages + Clock), who: CharacterId) {
    let now = game.now();
    let world = game.world();
    let rank = world.rank(who);
    let is_god = world
        .character(who)
        .is_some_and(|they| is_immortal(they, &rank));
    let mut list = List::default();
    let title = b"*** HEROES OF THIEVES WORLD ***";
    match is_god {
        true => list.centered(title, NARROW),
        false => list.line(title),
    }
    for (place, (points, hero)) in (1..).zip(best(world.known(), now)) {
        let mut line = format!("{place:2} [{:3}] ", hero.levels.learner().highest());
        if is_god {
            let days = days(now, hero.logon);
            let _ = write!(line, " [{days:3} days] ");
        }
        let _ = write!(line, "{points:3} points  ");
        let is = format!(" the {} {}", race::name(hero.race), classes(&hero.levels));
        list.line(&[line.as_bytes(), &hero.name, is.as_bytes()].concat());
    }
    list.centered(b"***** ***** ***** *****", NARROW);
    game.page(who, &list.0);
}

/// What a god is by how much they are trusted, from 10 down to 1.
const TRUSTED: [&str; 10] = [
    "Supreme Taco",
    "Implementor",
    "Administrator",
    "Co-Administrator",
    "Manager",
    "Co-Manager",
    "Staffer",
    "Associate",
    "File Clerk",
    "Grunt",
];

/// `listwiz`: the gods by how much they are trusted, the highest first.
pub fn gods_by_trust(game: &mut impl Pages, who: CharacterId) {
    let known = game.world().known();
    let mut list = List::default();
    let mut all = 0;
    for (trust, title) in (1..=10).rev().zip(TRUSTED) {
        let mut names = List::default();
        let many = names.names(known.all().filter(|god| god.trust == trust));
        if many == 0 {
            continue;
        }
        let plural = if many > 1 { "s" } else { "" };
        list.line(b"");
        let title = format!("{title}{plural} ({trust}) [{many}]");
        list.centered(title.as_bytes(), WIDE);
        list.0.extend(names.0);
        all += many;
    }
    list.line(b"");
    list.centered(format!("Total Immortals: {all}").as_bytes(), WIDE);
    list.line(b"");
    game.page(who, &list.0);
}

/// What a god does, with the bit of [`God::position`](savefile::record::God) for it.
const POSITIONS: [(u8, &str); 12] = [
    (0, "-- Project Manager --"),
    (1, "-- Assistant Managers --"),
    (2, "-- Head Builder --"),
    (3, "-- Head Questor --"),
    (10, "-- Senior Coders --"),
    (4, "-- Coders --"),
    (11, "-- Senior Builders --"),
    (5, "-- Builders --"),
    (7, "-- Questors --"),
    (9, "-- Webmaster --"),
    (6, "-- Ambassadors --"),
    (8, "-- Newbie Helpers --"),
];

/// `wizlist`: the gods by what they do. Whoever does several things is named for each.
pub fn gods_by_position(game: &mut impl Pages, who: CharacterId) {
    let known = game.world().known();
    let mut list = List::default();
    list.line(b"");
    for (bit, title) in POSITIONS {
        let does = |god: &&Renown| is_god(god) && god.position >> bit & 1 != 0;
        let mut names = List::default();
        if names.names(known.all().filter(does)) == 0 {
            continue;
        }
        list.centered(title.as_bytes(), WIDE);
        list.0.extend(names.0);
        list.line(b"");
    }
    game.page(who, &list.0);
}
