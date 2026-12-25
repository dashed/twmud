//! What a mortal may carry. How gold goes from one to another is in
//! [`live::money`](crate::world::live::money).

use crate::sight::trust;
use crate::telling::Telling;
use crate::world::live::CharacterId;
use crate::world::live::money::Purse;

/// Whoever has this much in hand gets no more from others.
pub(crate) const MOST_IN_HAND: i64 = 2_000_000;
/// `TRUST_SAINT`: a higher god gives and gets as much as they want.
const TRUST_SAINT: i32 = 3;

/// Whether somebody may give more gold to the other one. That one can go over the most by it, but
/// gets nothing after that.
pub fn may_give(game: &impl Telling, from: CharacterId, to: CharacterId) -> bool {
    let has = game.world().gold_in(Purse::Hand(to));
    has.is_some_and(|has| may_give_who_has(game, from, to, has))
}

/// The same, if the other one had this much in hand.
pub fn may_give_who_has(game: &impl Telling, from: CharacterId, to: CharacterId, has: i64) -> bool {
    has < MOST_IN_HAND || is_free(game, from) || is_free(game, to)
}

fn is_free(game: &impl Telling, who: CharacterId) -> bool {
    let is = game.world().character(who);
    is.is_some_and(|is| trust(is, &game.world().rank(who)) > TRUST_SAINT)
}
