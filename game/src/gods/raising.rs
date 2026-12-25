//! A god or a program gives a monster a level: `do_questup` in act.wizard.c.

use crate::commands::{halves, number};
use crate::find::{self, People, Wanted};
use crate::telling::{Making, Telling};
use crate::world::live::{Character, CharacterId};
use crate::world::making::GivenLevel;

const NO_SUCH: &str = "No mobile by that name in the world\n\r";
const FAILED: &str = "Internal failure, please report\n\r";

/// `questup NAME LEVEL`. Without a number it is level 1.
pub fn raise(game: &mut impl Making, who: CharacterId, argument: &[u8]) {
    if argument.is_empty() {
        return game.tell(who, "Syntax: questup <mob name> <desired level>\n");
    }
    let (name, behind) = halves(argument);
    let is_number = behind.first().is_some_and(u8::is_ascii_digit);
    let asked = number(behind).filter(|_| is_number).unwrap_or(1);
    let Some(whom) = find::person(game, who, Wanted::read(name), People::HereOrInTheWorld) else {
        return game.tell(who, FAILED);
    };
    let is_player = |is: &Character| is.is_player();
    if game.world().character(whom).is_none_or(is_player) {
        return game.tell(who, NO_SUCH);
    }
    let (world, random) = game.parts();
    let text = match world.gets_level(whom, GivenLevel::nearest(asked), random) {
        true => "Mobile has been updated\n\r",
        false => FAILED,
    };
    game.tell(who, text);
}
