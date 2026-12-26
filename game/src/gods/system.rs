//! What a god says to all who play, on no channel: `do_system` in act.wizard.c.

use crate::commands::whole;
use crate::telling::{Audience, Line, Telling};
use crate::world::live::{CharacterId, Kind};

/// Everybody reads it, also those who write. In another shape a god is a monster, and tells nobody.
pub fn system(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    let is = game.world().character(who);
    if is.is_none_or(|is| is.kind() != Kind::Player) {
        return;
    }
    let words = whole(argument);
    if words.is_empty() {
        return game.tell(who, "That must be a mistake...\n\r");
    }
    let text = [b"\n\r$CR", words, b"$CN\n\r"].concat();
    game.tell_all(Line::Colored(&text), Audience::EvenWriters);
}
