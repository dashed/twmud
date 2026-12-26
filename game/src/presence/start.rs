//! What happens to somebody who plays for the first time: `do_start` in act.wizard.c.

use super::Scene;
use crate::class::Class;
use crate::class::rise::first_levels;
use crate::movement::come_into;
use crate::newcomers::{self, Making, Parts};
use crate::recovery;
use crate::telling::{Audience, Line, Telling};
use crate::world::live::{Beginner, CharacterId, Place};
use crate::world::number::{ItemNumber, RoomNumber};

/// Something to eat and to drink, some light, and clothes.
const THINGS: [i32; 6] = [12, 12, 1, 14, 8, 13];

pub(super) fn begins(game: &mut impl Scene, who: CharacterId, sees_colors: bool) {
    let welcome = "Welcome to Thieves World.  Enjoy the game...\n\r";
    game.tell(who, welcome);
    let set = game.world().classes_of(who).unwrap_or_default().set;
    for class in first_levels(set) {
        if gains(game, who, class).is_none() {
            return;
        }
    }
    let now = game.now();
    let Parts { world, random, .. } = game.parts();
    world.begins(who, Beginner { now, sees_colors }, random);
    for thing in THINGS {
        let thing = ItemNumber(thing);
        if let Err(why) = newcomers::item(thing, Place::Carried(who), &mut game.parts()) {
            game.log(format!("No {thing} for a newcomer: {why:?}").as_bytes());
        }
    }
    recovery::is_well(game, who, now);
    if let Some(phoenix) = game.world().find_room(RoomNumber::PHOENIX) {
        // They stay where they are if they cannot go there.
        let _ = come_into(game, who, phoenix);
    }
}

/// They have one level more in this class, with all that comes of it, and everybody who plays reads of it:
/// `advance_level`. Nothing happens to whoever is gone or no player in their own body.
pub(crate) fn gains(
    game: &mut (impl Telling + Making),
    who: CharacterId,
    class: Class,
) -> Option<u8> {
    let Parts { world, random, .. } = game.parts();
    let level = world.gains_a_level(who, class, random)?;
    tells_of_a_level(game, who, level);
    Some(level)
}

/// Everybody who plays reads of each level that somebody reaches: `advance_level`.
pub(crate) fn tells_of_a_level(game: &mut impl Telling, who: CharacterId, level: u8) {
    let name = game
        .world()
        .character(who)
        .map(|is| &is.about().short_description);
    let name = name.map_or(&b""[..], |name| name.as_bytes());
    let text = [
        b"\n\r                $CBThieves World welcomes $Cg",
        name,
        format!("$CB to level $Cg{level}$Cg!\n\r").as_bytes(),
    ]
    .concat();
    game.tell_all(Line::Colored(&text), Audience::Everybody);
}
