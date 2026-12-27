//! What a mortal may carry. How gold goes from one to another is in
//! [`live::money`](crate::world::live::money).

use crate::telling::Telling;
use crate::world::live::money::{MOST, Purse};
use crate::world::live::{CharacterId, World};
use crate::world::trust;

/// The part a thief takes out of a purse, as far as their own holds it. A thief among
/// the monsters takes up to a tenth and whoever types the command up to a half.
pub(crate) fn stolen(world: &World, thief: CharacterId, victim: CharacterId, percent: i32) -> u32 {
    let has = |who| world.gold_in(Purse::Hand(who)).unwrap_or_default();
    let share = (has(victim) * i64::from(percent) / 100).min(i64::from(MOST) - has(thief));
    u32::try_from(share).unwrap_or_default()
}

/// Whoever has this much in hand gets no more from others.
pub(crate) const MOST_IN_HAND: i64 = 2_000_000;

/// Whether so many coins go into a hand that has this much. Whoever may have more gets as much as a number
/// has room for.
pub(crate) fn fits(has: i64, coins: i64, may_have_more: bool) -> bool {
    (has < MOST_IN_HAND || may_have_more) && has.saturating_add(coins) <= MOST.into()
}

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

/// Whether so much more goes into the hand of the other one, whom somebody gives it: `do_give`.
pub(crate) fn has_room(
    game: &impl Telling,
    from: CharacterId,
    to: CharacterId,
    coins: u32,
) -> bool {
    let has = game.world().gold_in(Purse::Hand(to));
    let may_have_more = is_free(game, from) || is_free(game, to);
    has.is_some_and(|has| fits(has, coins.into(), may_have_more))
}

/// Whoever is higher than a saint gives and gets as much as they want.
fn is_free(game: &impl Telling, who: CharacterId) -> bool {
    game.world().rank(who).trust > trust::SAINT
}

/// For everything that a hand can have, and every pile.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_purse() -> i64 {
        kani::any_where(|has: &i64| (0..=i64::from(MOST)).contains(has))
    }

    /// The hand has no more than a number holds after it. Whoever has less than two millions, and room,
    /// gets them, and who has more and may not gets none.
    #[kani::proof]
    fn a_hand_takes_what_it_has_room_for() {
        let (has, coins, may_have_more) = (any_purse(), any_purse(), kani::any());
        let has_room = has + coins <= i64::from(MOST);
        if fits(has, coins, may_have_more) {
            assert!(has_room && (may_have_more || has < 2_000_000));
        } else {
            assert!(!has_room || (!may_have_more && has >= 2_000_000));
        }
        kani::cover!(
            has == 1_999_999 && !may_have_more && has_room,
            "one less than the most"
        );
        kani::cover!(
            has == 2_000_000 && !may_have_more && has_room,
            "as much as the most"
        );
        kani::cover!(
            has == 2_000_000 && may_have_more && has_room,
            "a god has more"
        );
        kani::cover!(
            has + coins == i64::from(MOST) + 1,
            "one too many for a number"
        );
    }

    /// If only the hand counted and not what comes, it could have more than a number holds.
    #[kani::proof]
    #[kani::should_panic]
    fn what_comes_counts_too() {
        let (has, coins) = (any_purse(), any_purse());
        kani::cover!(has < MOST_IN_HAND, "they may get more");
        if has < MOST_IN_HAND {
            assert!(has + coins <= i64::from(MOST));
        }
    }
}
