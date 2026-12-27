//! What the jugglernaut does with the things it carries.

use super::Procedure;
use crate::random::Random;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, Gone, Place};
use rules::position::Position;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trick {
    Catch,
    Whirl,
    Fumble,
}

/// The library draw modulo n is number(0,n-1), even for a single
/// item. The old count in carry_items is a signed byte.
fn tries(random: &mut impl Random, items: usize) -> Option<(usize, Trick)> {
    let count = items as i8;
    if random.number(0, 2) != 0 || count < 1 {
        return None;
    }
    let which = random.number(0, i32::from(count) - 1);
    let trick = if random.number(0, 5) == 0 {
        Trick::Fumble
    } else if random.number(0, 1) == 0 {
        Trick::Whirl
    } else {
        Trick::Catch
    };
    Some((which as usize, trick))
}

pub(super) fn turn(scene: &mut impl Stage, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let Some(room) = world.room_of(who) else {
        return Ok(Procedure::GoesOn(here));
    };
    if world.character(who).ok_or(Gone)?.life().position().number() != Position::Standing as i8 {
        return Ok(Procedure::GoesOn(here));
    }
    let count = world.carried_count(who);
    let Some((which, trick)) = tries(scene.random(), count) else {
        return Ok(Procedure::GoesOn(here));
    };
    let hands = Place::Carried(who);
    let item = scene.world().items_in(hands).nth(which);
    let Some(item) = item else {
        return Ok(Procedure::GoesOn(here));
    };
    let words = match trick {
        Trick::Catch => "$n tosses $p high into the air and catches it.",
        Trick::Whirl => "$n sends $p whirling.",
        Trick::Fumble => "$n tosses $p but fumbles it!",
    };
    scene.act(&Act::new(words, who).with(item).hidden(), To::Room);
    if trick == Trick::Fumble && scene.world().place(item) == Some(hands) {
        let _ = scene.world_mut().put(item, Place::Room(room));
    }
    scene.world().still_there(who).map(Procedure::Everything)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[derive(Default)]
    struct Draws {
        n: usize,
        top: [i32; 4],
        given: [i32; 4],
    }

    impl Random for Draws {
        fn number(&mut self, from: i32, to: i32) -> i32 {
            assert!(from == 0 && to >= 0);
            let n = self.n;
            self.n += 1;
            self.top[n] = to;
            let value = kani::any_where(|value| 0 <= *value && *value <= to);
            self.given[n] = value;
            value
        }
        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("juggling draws from the first generator")
        }
    }

    #[kani::proof]
    fn one_carried_item_even_on_a_fumble() {
        let items: usize = kani::any();
        let byte = items as u8;
        let mut draws = Draws::default();
        let done = tries(&mut draws, items);
        let [starts, which, holds, high] = draws.given;
        assert_eq!(draws.top[0], 2);
        if starts != 0 || byte == 0 || byte > 127 {
            assert!(done.is_none() && draws.n == 1);
        } else {
            let (at, trick) = done.unwrap();
            assert!(at == which as usize && at < items);
            assert_eq!(draws.top[1] + 1, i32::from(byte));
            assert_eq!(draws.top[2], 5);
            if holds == 0 {
                assert!(trick == Trick::Fumble && draws.n == 3);
            } else {
                assert!(draws.n == 4 && draws.top[3] == 1);
                assert_eq!(trick, if high > 0 { Trick::Catch } else { Trick::Whirl });
            }
        }
        kani::cover!(items == 0 && starts == 0, "nothing to throw");
        kani::cover!(
            items == 1 && done == Some((0, Trick::Fumble)),
            "the only item"
        );
        kani::cover!(
            items == 2 && done == Some((1, Trick::Whirl)),
            "the second item"
        );
        kani::cover!(
            items == 127 && done == Some((126, Trick::Catch)),
            "last of a full count"
        );
    }
}
