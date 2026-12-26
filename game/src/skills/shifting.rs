//! How a shifter becomes something that has died: `do_shift` in skills.c. It needs a corpse that lies there, or
//! a sample of one, so it is not in the table of feats.

use super::shifter::INTO_A_SHAPE;
use super::user::Played;
use super::using::{Drawn, ask};
use crate::channels::log::all_gods_read;
use crate::commands::{Call, whole};
use crate::find::{Things, Wanted, item};
use crate::newcomers;
use crate::shapes;
use crate::telling::{Act, Telling, To};
use crate::world::live::{Corpse, ItemId, World};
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

    let mut shape = None;
    let drawn = able.draw_first(stage, &INTO_A_SHAPE, |stage| {
        if of.is_a_sample && of.kind == MonsterNumber(0) {
            return Some(Drawn::Badly);
        }
        let Some(new) = newcomers::monster_or_log(stage, of.kind) else {
            all_gods_read(stage, "screwup in shift skill.");
            stage.tell(me, shapes::NO_SUCH_BODY);
            return None;
        };
        // Even a shape too strong to take can light the room while they try.
        shapes::stands_by(stage, new, me);
        shape = Some(new);
        if stage.world().level_of(new) > stage.world().level_of(me) {
            Some(Drawn::Badly)
        } else if of.is_used_up {
            stage.tell(
                me,
                "It seems that you cannot find enough material to shift into.\n\r",
            );
            None
        } else {
            Some(Drawn::Well)
        }
    });
    if drawn == Some(Drawn::Badly) {
        let [own, others] = if shape.is_some() { TOO_WEAK } else { LOST };
        stage.tell(me, own);
        stage.act(&Act::new(others, me).hidden(), To::Room);
    }
    if let Some(shape) = shape
        && (drawn != Some(Drawn::Well) || shapes::shifts_into(stage, me, shape, remains).is_err())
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
