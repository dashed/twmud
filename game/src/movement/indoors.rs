//! Somebody goes inside or outside without a word on the direction: `enter` and `leave` of `act.move.c`.

use super::{Ground, Scene, exit, ground, walk};
use crate::commands::first_that_counts;
use crate::telling::Telling;
use crate::world::flags::DoorFlags;
use crate::world::live::CharacterId;
use crate::world::number::Direction;
use crate::world::template::Exit;

/// `do_enter`: through a door with that name, open or not, or into the next room that is inside.
pub fn enter(scene: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if !name.is_empty() {
        let is_it = |exit: &Exit, _: &Ground| exit.keyword.as_bytes().eq_ignore_ascii_case(&name);
        let text = [b"There is no ", name.as_slice(), b" here.\n\r"].concat();
        return goes(scene, who, is_it, &text);
    }
    if is_indoors(scene, who) {
        return scene.tell(who, "You are already indoors.\n\r");
    }
    let leads_in = |exit: &Exit, there: &Ground| is_open(exit) && there.indoors;
    let text = b"You can't seem to find anything to enter.\n\r";
    goes(scene, who, leads_in, text);
}

/// `do_leave`
pub fn leave(scene: &mut impl Scene, who: CharacterId) {
    if !is_indoors(scene, who) {
        return scene.tell(who, "You are outside.. where do you want to go?\n\r");
    }
    let leads_out = |exit: &Exit, there: &Ground| is_open(exit) && !there.indoors;
    let text = b"I see no obvious exits to the outside.\n\r";
    goes(scene, who, leads_out, text);
}

fn is_open(exit: &Exit) -> bool {
    !exit.flags.has(DoorFlags::CLOSED)
}

fn is_indoors(scene: &impl Scene, who: CharacterId) -> bool {
    let world = scene.world();
    let here = world.room_of(who).and_then(|room| ground(world, room));
    here.is_some_and(|here| here.indoors)
}

/// Somebody goes the first way that is like this, as if they had typed its direction. If there is none,
/// they read this.
fn goes(
    scene: &mut impl Scene,
    who: CharacterId,
    is_like_this: impl Fn(&Exit, &Ground) -> bool,
    or_reads: &[u8],
) {
    let world = scene.world();
    let leads = |way: &Direction| {
        let (exit, to) = exit(world, world.room_of(who)?, *way)?;
        Some(is_like_this(exit, &ground(world, to)?))
    };
    let mut ways = Direction::ALL.into_iter();
    match ways.find(|way| leads(way) == Some(true)) {
        Some(way) => walk(scene, who, way),
        None => scene.tell(who, or_reads),
    }
}
