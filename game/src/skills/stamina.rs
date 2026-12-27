//! Trading hit points for mana. A failed attempt costs the same hit points.

use super::feats::BY_ONE_DRAW;
use super::{Able, Drawn, Played};
use crate::commands::{number, whole};
use crate::pulse::ROUND;
use crate::recovery::body;
use crate::telling::Telling;

#[cfg(kani)]
mod proofs {
    use super::{Cannot, gain};

    #[kani::proof]
    fn five_hit_points_remain_and_all_mana_fits() {
        let spend: i32 = kani::any();
        let life: i32 = kani::any();
        let mana: i16 = kani::any();
        let most: i16 = kani::any();
        let left = i64::from(life) - i64::from(spend);
        let full = i64::from(spend) + i64::from(spend / 2);
        let available = i64::from(most) - i64::from(mana);
        match gain(spend, life, mana, most) {
            Err(Cannot::Negative) => assert!(spend < 0),
            Err(Cannot::TooWeak) => assert!(spend >= 0 && left < 5),
            Err(Cannot::TooMuch) => {
                assert!(spend >= 0 && left >= 5 && full > available);
                kani::cover!(spend > i32::MAX / 3);
            }
            Ok(got) => {
                assert!(spend >= 0 && left >= 5);
                assert_eq!(i64::from(got), full);
                assert!(full <= available);
                kani::cover!(got > 0 && spend % 2 == 1 && left == 5 && full == available);
                kani::cover!(got == 0);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cannot {
    Negative,
    TooWeak,
    TooMuch,
}

impl Cannot {
    fn text(self) -> &'static str {
        match self {
            Self::Negative => "nice try bozo\n\r",
            Self::TooWeak => "You don't have enough physical stamina to canibalize.\n\r",
            Self::TooMuch => "Your mind cannot handle that much extra energy.\n\r",
        }
    }
}

/// A nonzero digit anywhere in the first nine characters lets the number at the start count.
/// Even zero counts then, as in "0 1".
fn asked(argument: &[u8]) -> Option<i32> {
    let line = whole(argument);
    if line.iter().take(9).any(|&byte| matches!(byte, b'1'..=b'9')) {
        number(line)
    } else {
        None
    }
}

/// The whole gain has to fit. A damaged save can hold every signed count of hit points.
fn gain(spend: i32, life: i32, mana: i16, most: i16) -> Result<u32, Cannot> {
    if spend < 0 {
        return Err(Cannot::Negative);
    }
    if i64::from(life) - 5 < i64::from(spend) {
        return Err(Cannot::TooWeak);
    }
    let more = i64::from(spend) * 3 / 2;
    if i64::from(mana) + more > i64::from(most) {
        return Err(Cannot::TooMuch);
    }
    Ok(more as u32)
}

pub(super) fn convert(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let Some(spend) = asked(able.argument()) else {
        return stage.tell(me, "Please include a number after the command.\n\r");
    };
    let (Some(one), Some(body)) = (stage.world().character(me), body(stage, me, stage.now()))
    else {
        return;
    };
    let most = body.most_mana();
    let more = match gain(spend, one.life().hit_points(), one.energy().mana(), most) {
        Ok(more) => more,
        Err(why) => return stage.tell(me, why.text()),
    };
    let tried = able.draw(stage, &BY_ONE_DRAW);
    let text = match tried {
        Drawn::Well => "You sucessfully convert your stamina to Mental power.\n\r",
        Drawn::Badly => {
            "You try to canibalize your stamina but the energy escapes before you can harness it.\n\r"
        }
    };
    stage.tell(me, text);
    let world = stage.world_mut();
    world.drain_life(me, spend);
    if tried == Drawn::Well {
        world.mana_comes_back(me, more, most);
    }
    world.holds_back(me, 2 * ROUND);
}
