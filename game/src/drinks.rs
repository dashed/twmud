//! What there is to drink, and the containers that hold it. What somebody types about them is in
//! [`drinking`](crate::drinking).

use crate::world::code::Liquid;
use crate::world::live::Condition;
use crate::world::text::Text;

/// One line of the lists in constants.c: `drinks`, `drinknames` and `drink_aff`.
pub struct Drink {
    /// What somebody reads that they drink.
    pub called: &'static str,
    /// The word that a container with it has before its own.
    word: &'static str,
    /// How drunk, how full and how quenched four units of it make somebody.
    drunk: i32,
    full: i32,
    quenched: i32,
}

const fn drink(
    called: &'static str,
    word: &'static str,
    [drunk, full, quenched]: [i32; 3],
) -> Drink {
    Drink {
        called,
        word,
        drunk,
        full,
        quenched,
    }
}

/// By their numbers in the files.
const DRINKS: [Drink; 16] = [
    drink("water", "water", [0, 1, 10]),
    drink("beer", "beer", [3, 2, 5]),
    drink("wine", "wine", [5, 2, 5]),
    drink("ale", "ale", [2, 2, 5]),
    drink("dark ale", "ale", [1, 2, 5]),
    drink("whisky", "whisky", [6, 1, 4]),
    drink("lemonade", "lemonade", [0, 1, 8]),
    drink("firebreather", "firebreather", [10, 0, 0]),
    drink("local speciality", "local", [3, 3, 3]),
    drink("slime mold juice", "juice", [0, 4, -8]),
    drink("milk", "milk", [0, 3, 6]),
    drink("tea", "tea", [0, 1, 6]),
    drink("coffee", "coffee", [0, 1, 6]),
    drink("blood", "blood", [0, 2, -1]),
    drink("salt water", "salt", [0, 1, -2]),
    drink("coca cola", "cola", [0, 1, 5]),
];

impl Drink {
    pub fn of(liquid: Liquid) -> &'static Drink {
        &DRINKS[liquid as usize]
    }

    /// What four units of it do.
    pub fn gives(&self, which: Condition) -> i32 {
        match which {
            Condition::Drunk => self.drunk,
            Condition::Full => self.full,
            Condition::Quenched => self.quenched,
        }
    }

    /// How much of it somebody drinks at once who is quenched this much, if anything but chance says so.
    /// What makes drunk is drunk in smaller amounts.
    pub fn at_once(&self, quenched: i8) -> Option<i32> {
        (self.drunk > 0).then(|| (25 - i32::from(quenched)) / self.drunk)
    }

    /// The words of a container that has this in it from now on: `name_to_drinkcon`.
    pub fn named(&self, container: &Text) -> Text {
        [self.word.as_bytes(), container.as_bytes()]
            .join(&b' ')
            .into()
    }
}

/// The words of a container that has nothing in it any more. The first one goes if it is that of a drink,
/// and not the only one: `name_from_drinkcon`.
pub fn unnamed(container: &Text) -> Text {
    let words = container.as_bytes();
    let first = words.iter().position(|byte| *byte == b' ');
    let rest = first.and_then(|end| {
        let is_it = |drink: &Drink| drink.word.as_bytes().eq_ignore_ascii_case(&words[..end]);
        DRINKS.iter().any(is_it).then(|| &words[end + 1..])
    });
    rest.map_or_else(|| container.clone(), Text::from)
}

/// How much a container holds, and how much is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cup {
    pub holds: i32,
    pub has: i32,
}

/// What both have after somebody has poured the first into the second, which gets full if there is
/// enough. No more is there than before. One that has more than it holds, as an old save can have it,
/// loses what is left over it.
pub fn pour(from: Cup, to: Cup) -> (Cup, Cup) {
    let all = i64::from(from.has) + i64::from(to.has);
    let has = all.min(to.holds.into());
    let stays = (all - has).min(from.holds.into());
    let with = |cup: Cup, has: i64| Cup {
        // Both are between two numbers of the server.
        has: has as i32,
        ..cup
    };
    (with(from, stays), with(to, has))
}

/// For containers of every size, and as much in them as there can be. A damaged save can have less than
/// nothing in one, which is left out here.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// As the command asks for: something is in the first, and there is room in the second.
    fn any() -> (Cup, Cup) {
        let cup = || Cup {
            holds: kani::any_where(|holds: &i32| *holds >= 0),
            has: kani::any_where(|has: &i32| *has >= 0),
        };
        let (from, to) = (cup(), cup());
        kani::assume(from.has > 0 && to.has < to.holds);
        (from, to)
    }

    fn all(cups: (Cup, Cup)) -> i64 {
        i64::from(cups.0.has) + i64::from(cups.1.has)
    }

    #[kani::proof]
    fn pouring_makes_and_spills_nothing() {
        let (from, to) = any();
        let after = pour(from, to);
        kani::cover!(from.has > from.holds, "one from an old save has too much");
        kani::cover!(
            after.0.has == 0 && after.1.has < to.holds,
            "all of it has room"
        );
        kani::cover!(
            after.0.has > 0 && from.has <= from.holds,
            "some of it stays"
        );
        assert!(all(after) <= all((from, to)));
        if from.has <= from.holds {
            assert!(all(after) == all((from, to)));
        }
        assert!(after.1.has > to.has && after.1.has <= to.holds);
        assert!((0..from.has).contains(&after.0.has));
        assert!(after.0.has == 0 || after.1.has == to.holds);
    }

    /// As it was before patch 0321: the second one has all of it, and what is too much stays as well.
    #[kani::proof]
    #[kani::should_panic]
    fn a_cup_that_never_gets_full_is_noticed() {
        let (from, to) = any();
        kani::assume(all((from, to)) <= i32::MAX.into());
        let has = to.has + from.has;
        kani::cover!(has > to.holds, "there is too much");
        let after = (
            Cup {
                has: (has - to.holds).max(0),
                ..from
            },
            Cup { has, ..to },
        );
        assert!(all(after) <= all((from, to)));
    }
}
