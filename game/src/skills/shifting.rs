//! How a shifter becomes something that has died: `do_shift` in skills.c. It needs a corpse that lies there, or
//! a sample of one, so it is not in the table of feats.

use super::shifter::INTO_A_SHAPE;
use super::user::Played;
use super::using::{Drawn, ask};
use crate::channels::log::all_gods_read;
use crate::commands::{Call, whole};
use crate::find::{Things, Wanted, item};
use crate::shapes;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Corpse, ItemId, World};
use crate::world::number::MonsterNumber;

/// What they and the others read when it goes badly.
type Fails = [&'static str; 2];

const LOST: Fails = [
    "You attempt to shift but lose your concentration.\n\r",
    "$n atempts to shift but loses $s concentration.",
];
const TOO_WEAK: Fails = [
    "You skill is not powerful enough, yet.\n\r",
    "$n attempts to shift but is not powerful enough.",
];

/// Why nobody can have this shape, though the draw went well.
enum Cannot {
    /// It has cost as much as if that had gone badly.
    Fail(Fails),
    /// It costs nothing.
    Try(&'static str),
}

/// Somebody types `shift`, and what comes of it happens.
pub(super) fn shift(stage: &mut impl Played, call: Call) {
    let me = stage.player();
    let is_player = { stage.world().character(me) }.is_some_and(|is| is.is_player());
    if !is_player {
        return;
    }
    let Some(able) = ask(stage, call) else {
        return;
    };
    let name = whole(able.argument());
    if name.is_empty() {
        return stage.tell(me, "What corpse do you wish to shift into?\n\r");
    }
    let Some(remains) = item(stage, me, Wanted::read(name), Things::OnTheFloor) else {
        return stage.tell(me, "There's no corpse of that here.\n\r");
    };
    let Some(of) = Of::read(stage.world(), remains) else {
        return stage.tell(me, "That's not a corpse.\n\r");
    };

    let (mut shape, mut fails) = (None, LOST);
    let drawn = able.draw_first(stage, &INTO_A_SHAPE, |stage| match can_be(stage, me, of) {
        Ok(new) => {
            shape = Some(new);
            Some(Drawn::Well)
        }
        Err(Cannot::Fail(how)) => {
            fails = how;
            Some(Drawn::Badly)
        }
        Err(Cannot::Try(why)) => {
            stage.tell(me, why);
            None
        }
    });
    if drawn == Some(Drawn::Badly) {
        let [own, others] = fails;
        stage.tell(me, own);
        stage.act(&Act::new(others, me).hidden(), To::Room);
    }
    if let Some(shape) = shape
        && shapes::shifts_into(stage, me, shape, remains).is_err()
    {
        shapes::is_not_needed(stage, shape);
    }
}

/// What a corpse or a sample says of whose it was.
#[derive(Clone, Copy)]
struct Of {
    /// 0 for the corpse of a player, or one that was nobody's.
    kind: MonsterNumber,
    is_a_sample: bool,
    /// Too many samples were taken from it.
    is_used_up: bool,
}

impl Of {
    /// None for anything else.
    fn read(world: &World, item: ItemId) -> Option<Of> {
        let item = world.item(item)?;
        if let Some(kind) = item.sample() {
            return Some(Of {
                kind,
                is_a_sample: true,
                is_used_up: false,
            });
        }
        let kind = match item.corpse()? {
            Corpse::OfMonster(kind) => kind,
            Corpse::OfPlayer(_) | Corpse::OfNobody => MonsterNumber(0),
        };
        Some(Of {
            kind,
            is_a_sample: false,
            is_used_up: item.values[2] >= 3,
        })
    }
}

/// A new body of that kind, which is nowhere yet, if they can have it.
fn can_be(stage: &mut impl Played, me: CharacterId, of: Of) -> Result<CharacterId, Cannot> {
    if of.is_a_sample && of.kind == MonsterNumber(0) {
        return Err(Cannot::Fail(LOST));
    }
    let Ok(shape) = stage.calls(of.kind) else {
        all_gods_read(
            stage,
            &format!("Mobile (V) {} does not exist in database.", of.kind.0),
        );
        all_gods_read(stage, "screwup in shift skill.");
        return Err(Cannot::Try(shapes::NO_SUCH_BODY));
    };
    let world = stage.world();
    let cannot = if world.level_of(shape) > world.level_of(me) {
        Cannot::Fail(TOO_WEAK)
    } else if of.is_used_up {
        Cannot::Try("It seems that you cannot find enough material to shift into.\n\r")
    } else {
        return Ok(shape);
    };
    shapes::is_not_needed(stage, shape);
    Err(cannot)
}
