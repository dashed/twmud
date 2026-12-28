//! A berry that takes whoever eats it to the astral plane: `astral_berry` in spec_astral.c.

use crate::channels::{self, Channel, Listening};
use crate::commands::{CommandNumber, first_that_counts};
use crate::drinking::{self, Scene};
use crate::looking;
use crate::movement::come_into;
use crate::telling::{Act, Telling, To};
use crate::world::live::CharacterId;
use crate::world::number::{ItemNumber, RoomNumber};
use rules::position::Position;

pub const BERRY: ItemNumber = ItemNumber(552);
const EAT: CommandNumber = CommandNumber::of("eat");
/// Where the astral plane begins.
const PLANE: RoomNumber = RoomNumber(7601);

const TASTES: &str = "\n\rMy, that berry had an unusual taste!\n\r\
     ...UHO..I dont feel so good.\n\r\
     AARRRGGHHH!  You are torn out of reality as mortals know it.\n\r\
     You dift aimlessly in nothingness, for what seems like days.\n\r\
     When reality comes into focus...you are elsewhere?!?\n\r";
const IS_SEEN: &str = "\n\rA strange fuzziness forms around $n!\n\r\
     A tear in the fabric of reality appears above you...\n\r\
     $n is sucked up into the tear!\n\r\
     The tear disappears as quickly as it formed.\n\r\
     $n IS GONE!!!\n\r";
const SHOUT: &[u8] = b"AARRRGGGGHHH, I'm being sucked in....";

/// Somebody has typed a command where a berry is, and this behind it. Whether it takes that.
///
/// It is enough that one is there. Whoever is too full to eat it, or has none, goes there as well, and the
/// berry stays: see "Known and left alone" in compat/README.md.
pub fn hears(
    game: &mut (impl Scene + Listening),
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let (name, _) = first_that_counts(argument);
    if command != EAT || name != b"berry" {
        return false;
    }
    let life = game.world().character(who).map(|is| is.life());
    if life.is_some_and(|life| life.position() == Position::Fighting.into()) {
        game.tell(who, "You're much to busy for that.\n");
        return true;
    }
    drinking::eat(game, who, argument);
    game.tell(who, TASTES);
    channels::speak(game, who, Channel::Shout, SHOUT);
    game.act(&Act::new(IS_SEEN, who).hidden(), To::Room);
    // char_to_room sends them to the Void if the plane is gone.
    if let Some(plane) = game.world().find_room_or_void(PLANE)
        && come_into(game, who, plane).is_ok()
    {
        looking::look(game, who, b"");
    }
    true
}
