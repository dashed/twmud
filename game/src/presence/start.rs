//! What happens to somebody who plays for the first time: `do_start` in act.wizard.c.

use super::Scene;
use crate::class::rise::first_levels;
use crate::movement::come_into;
use crate::newcomers::Parts;
use crate::recovery;
use crate::telling::{Audience, Line, Telling};
use crate::world::live::{Beginner, CharacterId};
use crate::world::number::{ItemNumber, RoomNumber};

/// Something to eat and to drink, some light, and clothes.
const THINGS: [i32; 6] = [12, 12, 1, 14, 8, 13];

pub(super) fn begins(game: &mut impl Scene, who: CharacterId, sees_colors: bool) {
    let welcome = "Welcome to Thieves World.  Enjoy the game...\n\r";
    game.tell(who, welcome);
    let set = game.world().classes_of(who).unwrap_or_default().set;
    for class in first_levels(set) {
        let Parts { world, random, .. } = game.parts();
        let Some(level) = world.gains_a_level(who, class, random) else {
            return;
        };
        tells_of_a_level(game, who, level);
    }
    let now = game.now();
    let Parts { world, random, .. } = game.parts();
    world.begins(who, Beginner { now, sees_colors }, random);
    for thing in THINGS {
        game.gets(who, ItemNumber(thing));
    }
    recovery::is_well(game, who, now);
    if let Some(phoenix) = game.world().find_room(RoomNumber::PHOENIX) {
        // They stay where they are if they cannot go there.
        let _ = come_into(game, who, phoenix);
    }
}

/// Everybody who plays reads of each level that somebody reaches: `advance_level`.
pub(crate) fn tells_of_a_level(game: &mut impl Scene, who: CharacterId, level: u8) {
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
