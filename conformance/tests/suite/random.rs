//! The two generators of the C++ server, and those in `game::random::generators`, give the same
//! numbers from the same seeds, and the game makes the same of them.
//!
//! Use the GNU C library itself as the reference for both Rust and the stream that the C++
//! comparison drivers use on macOS.

#![cfg(target_env = "gnu")]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::random::Cpp;
use conformance::world;
use ephyra::{GenExt, gens};
use game::calendar::UnixTime;
use game::random::Random;
use game::random::generators::{Generators, Library, MitchellMoore};
use game::world::making::varied_item;

use crate::{cover, reaches};

/// `drive/random.c`, with the objects of the real server and its C library.
fn program() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("random", Build::Normal))
}

/// When a server started once.
const TIME: u32 = 1_750_000_000;

/// The first and the last seeds, those around the turn to a negative number, and a real one.
const SEEDS: [u32; 11] = [
    0,
    1,
    2,
    3,
    127_773, // where the library's own arithmetic turns
    TIME,
    i32::MAX as u32 - 1,
    i32::MAX as u32,
    i32::MAX as u32 + 1,
    i32::MAX as u32 + 2, // the negative of i32::MAX as a signed seed
    u32::MAX,
];

/// The place of the first number that is not the same.
fn first_difference(left: &[u32], right: &[u32]) -> Option<usize> {
    assert_eq!(left.len(), right.len());
    (0..left.len()).find(|&i| left[i] != right[i])
}

/// As many numbers as a server draws in days: 200,000 from each of eleven seeds, and 500 from each of
/// 3,000 others.
#[test]
fn the_library_draws_the_same_numbers() {
    let mut cpp = Cpp::new(program());
    let long = SEEDS.map(|seed| (seed, 200_000));
    let short = (0..3_000).map(|n: u32| (n.wrapping_mul(2_654_435_761), 500));
    for (seed, count) in long.into_iter().chain(short) {
        cpp.seed(seed, UnixTime(0));
        let mut rust = Library::seeded(seed);
        let numbers: Vec<u32> = (0..count).map(|_| rust.draw()).collect();
        let actual = cpp.library(count);
        let draws = cpp.for_drivers(seed, count);
        let difference = first_difference(&actual, &draws);
        assert_eq!(difference, None, "Mac comparison stream at seed {seed}");
        let difference = first_difference(&actual, &numbers);
        assert_eq!(difference, None, "seed {seed}");
    }
}

/// The same for the generator in xrand.c, which starts with a time.
#[test]
fn the_second_generator_draws_the_same_numbers() {
    let mut cpp = Cpp::new(program());
    let long = SEEDS.map(|seed| (i64::from(seed), 200_000));
    let short = (0..3_000).map(|day| (i64::from(TIME) + day * 86_401, 500));
    // After 2038 too, and before 1970.
    let far = [-1, i64::from(i32::MAX) + 1, 1 << 40].map(|time| (time, 1_000));
    for (time, count) in long.into_iter().chain(short).chain(far) {
        cpp.seed(1, UnixTime(time));
        let mut rust = MitchellMoore::at(UnixTime(time));
        let numbers: Vec<u32> = (0..count).map(|_| rust.draw()).collect();
        let difference = first_difference(&cpp.second(count), &numbers);
        assert_eq!(difference, None, "time {time}");
    }
}

/// What the game asks for.
#[derive(Clone, Copy, Debug)]
enum Draw {
    Number(i32, i32),
    Dice(i32, i32),
    Range(i32, i32),
    Percent,
}

impl Draw {
    fn from(self, random: &mut impl Random) -> i32 {
        match self {
            Draw::Number(from, to) => random.number(from, to),
            Draw::Dice(count, sides) => random.dice(count, sides),
            Draw::Range(from, to) => random.number_range(from, to),
            Draw::Percent => random.percent(),
        }
    }

    /// Whether the C++ server works this out within its numbers of 32 bits, and comes back.
    fn is_defined(self) -> bool {
        let (Draw::Number(from, to) | Draw::Range(from, to)) = self else {
            return true;
        };
        let span = i64::from(to) - i64::from(from) + 1;
        i64::from(i32::MIN) < span
            && span <= i64::from(i32::MAX)
            && !(matches!(self, Draw::Range(..)) && span > 1 << 30)
    }

    fn kind(self) -> &'static str {
        match self {
            Draw::Number(from, to) | Draw::Range(from, to) if to < from.saturating_sub(1) => {
                "bounds that are far the wrong way round"
            }
            Draw::Number(from, to) | Draw::Range(from, to) if to < from => "to just below from",
            Draw::Number(from, to) | Draw::Range(from, to) if to == from => "no choice",
            Draw::Number(..) => "a number",
            Draw::Range(..) => "a number from the second generator",
            Draw::Dice(count, _) if count <= 0 => "no dice",
            Draw::Dice(_, sides) if sides <= 0 => "dice without sides",
            Draw::Dice(count, sides) if count.checked_mul(sides).is_none() => "a sum of 32 bits",
            Draw::Dice(..) => "dice",
            Draw::Percent => "percent",
        }
    }
}

const KINDS: [&str; 10] = [
    "bounds that are far the wrong way round",
    "to just below from",
    "no choice",
    "a number",
    "a number from the second generator",
    "no dice",
    "dice without sides",
    "a sum of 32 bits",
    "dice",
    "percent",
];

/// 40 draws of all kinds after each other, from any seeds: both servers give the same, and are
/// then at the same place in both streams.
#[test]
fn every_draw_is_the_same_in_rust() {
    let mut cpp = Cpp::new(program());
    let bound = || {
        gens::one_of(vec![
            gens::int(-3..=12).boxed(),
            gens::int(-2_000..=2_000).boxed(),
            gens::pick_from(vec![
                i32::MIN,
                i32::MIN + 1,
                1 << 30,
                i32::MAX - 1,
                i32::MAX,
            ])
            .boxed(),
        ])
    };
    let draw = (gens::int(0..=6), bound(), bound()).map(|(kind, a, b)| match kind {
        0 | 1 => Draw::Number(a, b),
        2 | 3 => Draw::Range(a, b),
        4 => Draw::Percent,
        5 => Draw::Dice(a.clamp(-1, 20), b),
        _ => Draw::Number(a, a.saturating_sub(1)),
    });
    let inputs = (
        gens::int(0..=u32::MAX),
        gens::int(0..=1i64 << 33),
        gens::vec(draw).len(1..=40),
    );
    reaches(&KINDS, 1_500, inputs, |(seed, time, draws)| {
        let time = UnixTime(time);
        cpp.seed(seed, time);
        let mut rust = Generators::new(Library::seeded(seed), MitchellMoore::at(time));
        let mut seen = std::collections::BTreeSet::new();
        for (n, draw) in draws
            .into_iter()
            .filter(|draw| draw.is_defined())
            .enumerate()
        {
            seen.insert(draw.kind());
            assert_eq!(draw.from(&mut rust), draw.from(&mut cpp), "{n}: {draw:?}");
        }
        for kind in KINDS {
            cover(seen.contains(kind), kind);
        }
        assert_eq!(cpp.library(1), [rust.library.draw()]);
        assert_eq!(cpp.second(1), [rust.second.draw()]);
    });
}

/// From how many numbers the second generator was asked for one, at most.
struct Widest(Generators, i64);

impl Random for Widest {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.0.number(from, to)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        self.1 = self.1.max(i64::from(to) - i64::from(from) + 1);
        self.0.number_range(from, to)
    }
}

/// The second generator draws 24 bits, so it has no more than 2^24 numbers to choose from. Only
/// for items does a file say how many it is asked for, and no shipped one comes near: the most
/// are the thousand that each item is drawn from. A drunken step takes one of 4, and `percent`
/// one of 100.
#[test]
fn no_shipped_item_asks_for_more_than_a_thousand_numbers() {
    let mut random = Widest(Generators::at(UnixTime(TIME.into())), 0);
    let items = &world::shipped().items;
    assert!(items.len() > 2_000, "{} items", items.len());
    for item in items.iter() {
        varied_item(item, &mut random);
    }
    assert_eq!(random.1, 1_000);
}
