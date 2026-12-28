//! What a reset of a zone does must be the same in `game` and in the C++ server: `drive/zones.c`
//! calls the server's own functions.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::OnceLock;

use conformance::compile::{self, Build};
use conformance::drive::Program;
use conformance::places::blank;
use conformance::random::Prepared;
use conformance::world::Seeded;
use conformance::zones;
use game::world::code::{Code, Coded, ItemKind};

use game::world::making;
use game::world::number::ItemNumber;
use game::world::template::Effect;
use game::world::text::Text;
use game::zones::limit::is_item_wanted;
use game::zones::reset::Start;

mod faults;
mod resets;

fn program() -> &'static Path {
    static DRIVER: OnceLock<&Path> = OnceLock::new();
    let build = || Box::leak(compile::driver("zones", Build::Normal).into_boxed_path());
    DRIVER.get_or_init(|| build())
}

/// An item that is to get a property, and the random numbers for it.
#[derive(Clone, Debug)]
struct Case {
    kind: i8,
    level: i64,
    /// How long its name is, and how many effects it has already.
    length: usize,
    taken: usize,
    script: Vec<i64>,
    /// These are all that it may ask for. Otherwise they go on from a seed.
    whole: bool,
}

impl Case {
    fn sword(script: &[i64]) -> Case {
        Case {
            kind: 5,
            level: 125,
            length: 10,
            taken: 0,
            script: script.to_vec(),
            whole: false,
        }
    }

    /// What `game` makes of it, and which numbers it asked for.
    fn rust(&self) -> (String, Vec<(i32, i32)>) {
        self.with(None)
    }

    fn with(&self, chosen: Option<making::Chosen>) -> (String, Vec<(i32, i32)>) {
        let mut item = blank(ItemNumber::NONE);
        item.kind = Coded::from_number(self.kind);
        item.level = self.level;
        item.short_description = Text::from(&vec![b'x'; self.length][..]);
        item.name = Text::from(&b"thing"[..]);
        for (which, effect) in item.effects.iter_mut().enumerate().take(self.taken) {
            *effect = Effect {
                on: 10,
                by: which as i64,
            };
        }
        let mut random = Prepared::new(&self.script);
        if !self.whole {
            random = random.then(0);
        }
        if let Some(property) = chosen {
            let added = property.apply_property(&mut item, &mut random);
            assert_eq!(added, self.taken < item.effects.len());
        } else {
            making::add_property(&mut item, &mut random);
        }
        (zones::item(&item, item.values), random.asked)
    }

    fn prepare(&self, driver: &mut Program) {
        let script: Vec<_> = self.script.iter().map(i64::to_string).collect();
        assert_eq!(
            driver.lines(&format!("script {}", script.join(" "))),
            [""; 0]
        );
        if !self.whole {
            assert_eq!(driver.lines("then 0"), [""; 0]);
        }
    }

    #[track_caller]
    fn compare(&self, driver: &mut Program) {
        self.prepare(driver);
        let request = format!(
            "property {} {} {} {}",
            self.kind, self.level, self.length, self.taken
        );
        let (item, asked) = self.rust();
        let ours = [item, format!("drawn {}", asked.len())];
        assert_eq!(driver.lines(&request), ours, "{self:?}");
    }
}

/// Every group and every property that a new item can get: how often it comes, for which kinds
/// and from which level on, and each number that it can give. The random numbers are chosen so that
/// each is picked, by both servers, and so that it just is and just is not.
#[test]
fn every_random_property_is_as_in_the_original() {
    /// The numbers that lead to a group.
    fn explore(path: &[i64], driver: &mut Program, names: &mut Vec<String>) {
        // The next number says which one in the group.
        let (_, last) = Case::sword(path).rust().1[path.len()];
        for which in 0..=i64::from(last) {
            let with = |thrown: i64| [path, &[which, thrown]].concat();
            // How low the second number has to be.
            let picked = Case::sword(&with(0)).rust();
            let (mut low, mut high) = (0, 100_000);
            while high - low > 1 {
                let middle = (low + high) / 2;
                match Case::sword(&with(middle)).rust() == picked {
                    true => low = middle,
                    false => high = middle,
                }
            }
            for thrown in [low, high] {
                Case::sword(&with(thrown)).compare(driver);
            }
            let path = with(0);
            for level in 0..=45 {
                let sword = Case::sword(&path);
                Case { level, ..sword }.compare(driver);
            }
            for kind in 0..=27 {
                let sword = Case::sword(&path);
                Case { kind, ..sword }.compare(driver);
            }
            match picked.1.get(path.len()) {
                // One of a group again.
                Some((0, _)) => explore(&path, driver, names),
                more => {
                    names.push(picked.0);
                    for by in more.map_or(0..=0, |(from, to)| 0..=i64::from(to - from + 1)) {
                        let sword = Case::sword(&[&path[..], &[by]].concat());
                        Case {
                            whole: true,
                            ..sword
                        }
                        .compare(driver);
                    }
                }
            }
        }
    }
    let mut driver = Program::new(program());
    let mut names = Vec::new();
    explore(&[], &mut driver, &mut names);
    assert_eq!(names.len(), 229);

    // A god may name any of the 236 rows, including the seven that never
    // come by chance. Level, kind and the ordinary weights have no say.
    let catalogue = driver.lines("catalogue");
    assert_eq!(catalogue.len(), 236);
    let mut first = std::collections::BTreeMap::new();
    for (at, row) in catalogue.iter().enumerate() {
        let (number, name) = row.split_once(' ').unwrap();
        let entry = format!("Rand. Obj: ({number}) ({name}).");
        let chosen = making::Chosen::numbered(at as i64).unwrap();
        assert_eq!(chosen.entry(), entry);
        let original = first.entry(name).or_insert(entry);
        let named = making::Chosen::named(&name.as_bytes().to_ascii_uppercase()).unwrap();
        assert_eq!(&named.entry(), &*original);
        for (length, taken) in [(10, 0), (49, 4), (10, 5)] {
            let item = Case {
                kind: 1,
                level: 0,
                length,
                taken,
                script: vec![17],
                whole: true,
            };
            let (after, draws) = item.with(Some(chosen));
            item.prepare(&mut driver);
            let request = format!("chosen {at} 1 0 {length} {taken}");
            let ours = [after, format!("drawn {}", draws.len())];
            assert_eq!(driver.lines(&request), ours, "{at} {name} {taken}");
        }
    }
    assert!(making::Chosen::numbered(catalogue.len() as i64).is_none());

    // A name of more than 49 letters stays as it is, and so does an item without a free place.
    for length in 0..=60 {
        for taken in 0..=5 {
            for path in [&[0, 0, 0, 0][..], &[3, 0, 0, 0, 1, 0, 0]] {
                Case {
                    length,
                    taken,
                    whole: true,
                    ..Case::sword(path)
                }
                .compare(&mut driver);
            }
        }
    }
}

/// Whoever asks for more numbers than were prepared ends with a message, on both sides. This one
/// throws too high for the first group, and would throw again until something fits.
#[test]
fn nobody_goes_on_without_numbers() {
    fn message(test: impl FnOnce()) -> String {
        let ended = catch_unwind(AssertUnwindSafe(test)).expect_err("it went on");
        *ended.downcast().expect("a message with what is wrong")
    }
    let sword = Case::sword(&[0, 99_999]);
    let case = Case {
        whole: true,
        ..sword
    };
    let ours = message(|| drop(case.rust()));
    assert_eq!(ours, "one from 0 to 8 is wanted, and only 2 were prepared");

    let mut driver = Program::new(program());
    case.prepare(&mut driver);
    let theirs = message(|| drop(driver.lines("property 5 125 10 0")));
    let why = "random() is asked again, and only 2 numbers were prepared";
    assert!(theirs.contains(why), "{theirs}");
}

/// Which items stay: for every kind and the levels where their chance changes, with every limit and
/// count around those that mean something, and with the same random numbers.
#[test]
fn every_limit_is_as_in_the_original() {
    let mut driver = Program::new(program());
    driver.lines("seed 5");
    let mut random = Seeded::new(5);
    let mut seen = [0; 2];
    let last = ItemKind::ALL.iter().map(|kind| kind.number()).max();
    let ordinary = (0..=last.unwrap() + 1)
        .flat_map(|kind| [0, 99, 100, 119, 120].map(|level| (kind, level)));
    // A long in the file, an int at the limit check. Keep all ordinary draws in order.
    let outside = [
        (ItemKind::Light.number(), i64::from(i32::MAX) + 1),
        (ItemKind::Light.number(), i64::from(i32::MIN) - 1),
    ];
    for (kind, level) in ordinary.chain(outside) {
        let lines = driver.lines(&format!("limits {kind} {level}"));
        assert_eq!(lines.len(), 9);
        let mut lines = lines.iter().flat_map(|line| line.bytes());
        for limit in -3..=5 {
            for start in [Start::First, Start::Later] {
                for count in 0..=6 {
                    for _ in 0..100 {
                        let kind = Coded::from_number(kind);
                        let stays =
                            is_item_wanted(limit, count, start, kind, level, &mut random);
                        let said = lines.next().unwrap() == b'1';
                        let what = (kind, level, limit, start, count);
                        assert_eq!(stays, said, "{what:?}");
                        seen[usize::from(stays)] += 1;
                    }
                }
            }
        }
    }
    assert!(seen.iter().all(|&times| times > 100_000), "{seen:?}");
}
