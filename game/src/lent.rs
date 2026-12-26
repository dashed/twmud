//! What the gods lend to somebody who has nothing: `give_reimb_items` in act.wizard.c. They lend it to
//! whoever begs at a fountain in a night of chaos, and to a player who has lost their things: `reimb`.
//!
//! It fades away after a while, but not once it has been in a save: see "What perishes does not after a
//! login" in compat/README.md.

use crate::decay::{self, How};
use crate::newcomers::{self, Finish, Making};
use crate::world::live::{CharacterId, Place};
use crate::world::number::ItemNumber;

/// The number of each thing, and the level from which on somebody gets it. The levels only rise.
const THINGS: [(i32, u8); 19] = [
    // A shield, a dagger, a light, gloves and a ring.
    (166, 0),
    (167, 0),
    (168, 0),
    (169, 0),
    (170, 0),
    // Another ring, a crown and boots.
    (170, 6),
    (171, 6),
    (177, 6),
    // Armor, sleeves and a cloak.
    (165, 15),
    (173, 15),
    (174, 15),
    // Another cloak, a belt and a tunic.
    (174, 25),
    (176, 25),
    (179, 25),
    // Leggings, two bracelets, a dagger to throw and a crystal.
    (172, 40),
    (175, 40),
    (175, 40),
    (178, 40),
    (180, 40),
];

/// So many hours a thing has when it is lent: `LENT_FOR` in act.wizard.c. In each hour of the game [`decay`]
/// takes 2 of them, and `recovery` 1 more from what a player carries and 2 from what they wear. So it is there
/// for 119 hours if it lies somewhere, for 80 if it is carried and for 60 if it is worn, and in the hour
/// before the last one it says so.
const HOURS: i32 = 240;

/// They carry all things for somebody of this level from now on, whatever they have already. What no file
/// describes is left out.
pub fn lends(game: &mut impl Making, who: CharacterId, level: u8) {
    for (kind, _) in THINGS.iter().take_while(|(_, from)| *from <= level) {
        let place = Place::Carried(who);
        let Ok(item) = newcomers::item_or_log(game, ItemNumber(*kind), place, Finish::Varied)
        else {
            continue;
        };
        let begins = decay::begin(item, How::Fades, HOURS, game.world_mut());
        debug_assert!(begins, "what is new does not perish yet");
    }
}
