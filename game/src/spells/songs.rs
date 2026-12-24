//! What a song needs that a spell does not.

use super::working::{Magic, reads};
use crate::slot::Slot;
use crate::telling::{Act, Phrase, Telling, To};
use crate::world::live::CharacterId;
use crate::world::number::ItemNumber;

/// What a song can be played on. The server has two more in its list, and cannot play them: the
/// Bardic Flute (32311), which stands first, and the Orb of Sounds (6778), which stands last. It
/// also means to ask for a better one for a better song, and never does.
const INSTRUMENTS: [ItemNumber; 8] = [
    ItemNumber(32312),
    ItemNumber(32313),
    ItemNumber(32314),
    ItemNumber(32315),
    ItemNumber(32316),
    ItemNumber(6705),
    ItemNumber(6720),
    ItemNumber(6722),
];

/// Whether they hold something to play on. If not, they read so: `is_hold_instrument` in magic.c.
pub(super) fn has_instrument(stage: &mut impl Magic, who: CharacterId) -> bool {
    let world = stage.world();
    let held = world
        .worn(who, Slot::Held)
        .and_then(|held| world.item(held));
    let Some(held) = held else {
        reads(
            stage,
            who,
            "You must hold an instrument to play your songs!\n\r",
        );
        return false;
    };
    if INSTRUMENTS.contains(&held.number()) {
        return true;
    }
    let text = Phrase::from("You cannot play on ")
        .words(held.short_description.as_bytes())
        .then("!!!\n\r");
    stage.act(&Act::new(text, who).hidden(), To::Actor);
    false
}
