//! What somebody reads when a monster begins to hate or fear them. Whom it hates is the world's:
//! [`World::begins_to_feel`](crate::world::live::World::begins_to_feel).

use crate::sight::is_immortal;
use crate::telling::{Stage, Telling};
use crate::world::live::{CharacterId, Feeling};

/// From now on `who` hates or fears `whom` in person. Only gods read that. `AddHated` and `AddFeared`.
pub fn begin(game: &mut impl Stage, feeling: Feeling, who: CharacterId, whom: CharacterId) {
    let begins = game.world_mut().begins_to_feel(feeling, who, whom);
    let is_god = |is| is_immortal(is, &game.world().rank(whom));
    if begins && game.world().character(whom).is_some_and(is_god) {
        let text = match feeling {
            Feeling::Hate => "---Someone hates you.\n\r",
            Feeling::Fear => "---Someone fears you.(as well they should)\n\r",
        };
        game.tell(whom, text);
    }
}
