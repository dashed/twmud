//! What a god says to all who play, on no channel: `do_system` in act.wizard.c.

use crate::commands::whole;
use crate::telling::{Audience, Line, Telling};
use crate::world::live::CharacterId;

/// Somebody types `system` and this behind it.
pub fn system(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    match whole(argument) {
        b"" if game.world().is_themselves(who) => game.tell(who, "That must be a mistake...\n\r"),
        words => tells_all(game, who, words),
    }
}

/// Everybody reads it, also those who write. In another shape a god is a monster, and tells nobody.
pub fn tells_all(game: &mut impl Telling, who: CharacterId, words: &[u8]) {
    if game.world().is_themselves(who) {
        let text = [b"\n\r$CR", words, b"$CN\n\r"].concat();
        game.tell_all(Line::Colored(&text), Audience::EvenWriters);
    }
}
