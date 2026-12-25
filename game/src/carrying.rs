//! What somebody may have with them: from act.obj1.c and utility.c of the C++ server.

use crate::sight::is_immortal;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, ItemId};

/// Whether somebody has the level for a thing. If not, they read so: `IsLevelOk`.
pub fn may_use(game: &mut impl Stage, who: CharacterId, item: ItemId) -> bool {
    let world = game.world();
    let (Some(is), Some(thing)) = (world.character(who), world.item(item)) else {
        return false;
    };
    let may = i64::from(is.life().level()) >= thing.level || is_immortal(is, &world.rank(who));
    if !may {
        let text = "You feel far too puny to use $p.";
        game.act(&Act::new(text, who).with(item), To::Actor);
    }
    may
}
