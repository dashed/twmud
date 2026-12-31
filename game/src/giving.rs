//! What goes from hand to hand: `do_give` in act.obj1.c of the C++ server.
//!
//! It goes through [`handing`], which saves everybody who has got something, and whoever gave it. Here is who
//! may have what, and what everybody reads.

use crate::carrying::can_let_go;
use crate::channels::log::all_gods_read;
use crate::commands::{first_that_counts, number};
use crate::find::{self, Asked, Each, People, Wanted};
use crate::gold;
use crate::player::saving::handover::Outcome;
use crate::player::saving::{CannotGive, Hands, Owner, Saving, handing_outcome};
use crate::program::is_number;
use crate::telling::{self, Act, Line, Telling, To};
use crate::world::live::money::Purse;
use crate::world::live::{CharacterId, ItemId, Place};
use crate::world::trust;

/// From this level on, not everybody can have a thing.
const POWERFUL: i64 = 41;
/// So many levels may somebody be below that of a powerful thing.
const BELOW: i64 = 10;

/// What a monster has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    Thing(ItemId),
    Coins(u32),
}

pub trait Scene: Saving {
    /// The programs run that `to` has for this. After it anybody and anything can be gone.
    fn has_got(&mut self, to: CharacterId, from: CharacterId, gift: Gift);
}

/// Somebody types `give` and this behind it.
pub fn give(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (what, rest) = first_that_counts(argument);
    // No word at all is a number, too: `is_number`.
    if is_number(&what) {
        return give_coins(game, who, number(&what).unwrap_or(0), rest);
    }
    let (to, _) = first_that_counts(rest);
    if to.is_empty() {
        return game.tell(who, "Give what to who?\n\r");
    }
    give_things(game, who, Asked::of_a_name(&what), Wanted::read(&to));
}

fn give_coins(game: &mut impl Scene, who: CharacterId, coins: i32, rest: &[u8]) {
    let (word, rest) = first_that_counts(rest);
    if !matches!(&word[..], b"coins" | b"coin") {
        return game.tell(who, "Sorry, you can't do that (yet)...\n\r");
    }
    let Ok(coins) = u32::try_from(coins) else {
        return game.tell(who, "Sorry, you can't do that!\n\r");
    };
    let world = game.world();
    // They give what they do not have, and have as much as before.
    let is_made = world.rank(who).trust >= trust::DEMIGOD;
    let has = world.gold_in(Purse::Hand(who)).unwrap_or_default();
    if has < coins.into() && !is_made {
        return game.tell(who, "You haven't got that many coins!\n\r");
    }
    let (name, _) = first_that_counts(rest);
    let is_named = !name.is_empty();
    let to = is_named.then(|| find::person(game, who, Wanted::read(&name), People::Here));
    let Some(to) = to.flatten() else {
        return game.tell(who, "To who?\n\r");
    };
    if coins == 0 {
        return game.tell(who, "Ok.\n\r");
    }
    let world = game.world();
    if world.is_a_pool(to) {
        return game.tell(who, "You can't give anything to that.\n\r");
    }
    if !gold::has_room(game, who, to, coins) {
        game.tell(who, "That person cant carry any more coins.\n\r");
        return game.tell(to, "You cant carry any more coins!  Visit a bank.\n\r");
    }
    let paired = game.is_paired();
    let (paid, outcome) = handing_outcome(game, |game, hands| {
        let res = hands.pay(game, (who, to), coins, is_made);
        if res.is_ok() && !paired {
            tell_coins_given(game, who, to, coins);
        }
        res
    });
    match (paid, outcome) {
        (Ok(()), Outcome::Written) => {
            if paired {
                tell_coins_given(game, who, to, coins);
            }
            game.has_got(to, who, Gift::Coins(coins));
            is_logged(game, who, to, coins);
        }
        (Err(CannotGive::Refused(_)), _) => {
            game.tell(who, "That person cant carry any more coins.\n\r");
            game.tell(to, "You cant carry any more coins!  Visit a bank.\n\r");
        }
        (Err(CannotGive::Recovering), _) | (Ok(()), Outcome::Refused) => {
            game.tell(
                who,
                "You cannot give that right now, so nothing changed hands.\n\r",
            );
        }
        (Ok(()), Outcome::Recovering) => {}
    }
}

fn tell_coins_given(game: &mut impl Scene, who: CharacterId, to: CharacterId, coins: u32) {
    game.tell(who, "Ok.\n\r");
    let text = format!(" gives you {coins} gold coins.\n\r");
    let text = [telling::name(game, who, to), text.as_bytes()].concat();
    game.tell(to, &text);
    let act = Act::new("$n gives some gold to $N.", who).towards(to);
    game.act(&act.hidden().unnoticed(), To::Room);
}

/// The log has it when much gold goes to somebody who has much, unless one of the highest gods gives it. The
/// highest are not watched.
fn is_logged(game: &mut impl Scene, who: CharacterId, to: CharacterId, coins: u32) {
    let world = game.world();
    let has = world.gold_in(Purse::Hand(to)).unwrap_or_default();
    if has > 500_000 && coins > 100_000 && world.rank(who).trust < trust::IMPLEMENTOR {
        let name = |one| world.name_of(world.who_is(one)).unwrap_or_default();
        let gave = format!(" gave {coins} coins to ");
        let text = [name(who), gave.as_bytes(), name(to)].concat();
        all_gods_read(game, &text);
    }
}

/// A delivery looks up the recipient again for each item, just as a gift does.
pub(crate) fn give_things(
    game: &mut impl Scene,
    who: CharacterId,
    asked: Asked<'_>,
    to: Wanted<'_>,
) {
    let paired = game.is_paired();
    let mut each = Each::of(game.world(), who, asked, Place::Carried(who));
    let mut deferred: Vec<(ItemId, CharacterId)> = Vec::new();
    let (finished, outcome) = handing_outcome(game, |game, hands| {
        while let Some(item) = each.next(game) {
            if !gives(game, hands, who, item, to, &mut deferred) {
                return false;
            }
        }
        // Also after the last of `all.sword`.
        if !paired && (matches!(asked, Asked::Every(_)) || each.is_short()) {
            game.tell(who, "You do not seem to have anything like that.\n\r");
        }
        true
    });
    match outcome {
        Outcome::Written => {
            announce_player_gifts(game, who, &mut deferred);
            // Also after the last of `all.sword`.
            if paired && finished && (matches!(asked, Asked::Every(_)) || each.is_short()) {
                game.tell(who, "You do not seem to have anything like that.\n\r");
            }
        }
        Outcome::Refused => {
            deferred.clear();
            game.tell(
                who,
                "You cannot give that right now, so nothing changed hands.\n\r",
            );
        }
        Outcome::Recovering => deferred.clear(),
    }
}

fn announce_player_gifts(
    game: &mut impl Scene,
    who: CharacterId,
    deferred: &mut Vec<(ItemId, CharacterId)>,
) {
    for (item, to) in deferred.drain(..) {
        let act = |text| Act::new(text, who).towards(to).with(item);
        game.act(&act("$n gives $p to $N.").hidden(), To::Room);
        game.act(&act("$n gives you $p."), To::Other);
        game.act(&act("You give $p to $N"), To::Actor);
        game.has_got(to, who, Gift::Thing(item));
    }
}

/// Whether the other one has it now. If not, whoever gives it has read why.
fn gives(
    game: &mut impl Scene,
    hands: &mut Hands,
    who: CharacterId,
    item: ItemId,
    to: Wanted<'_>,
    deferred: &mut Vec<(ItemId, CharacterId)>,
) -> bool {
    let to = match may_go_to(game, who, item, to) {
        Ok(to) => to,
        Err(why_not) => {
            game.tell(who, why_not);
            return false;
        }
    };
    let act = |text| Act::new(text, who).towards(to);
    let world = game.world();
    if !world.can_hold_more(to) {
        let full = act("$N seems to have $S hands full.");
        game.act(&full.unnoticed(), To::Actor);
        return false;
    }
    if !world.can_lift(to, item) {
        game.act(&act("$E can't carry that much weight."), To::Actor);
        return false;
    }
    let paired = game.is_paired() && who.keeps_it(game) && to.keeps_it(game);
    if !deferred.is_empty() && deferred.last().is_some_and(|&(_, prev)| prev != to) {
        match hands.flush(game) {
            Outcome::Written => announce_player_gifts(game, who, deferred),
            Outcome::Refused => {
                deferred.clear();
                game.tell(
                    who,
                    "You cannot give that right now, so nothing changed hands.\n\r",
                );
                return false;
            }
            Outcome::Recovering => {
                deferred.clear();
                return false;
            }
        }
    }
    match hands.give(game, item, to) {
        Ok(()) => {}
        Err(CannotGive::Recovering) => {
            game.tell(
                who,
                "You cannot give that right now, so nothing changed hands.\n\r",
            );
            return false;
        }
        Err(CannotGive::Refused(_)) => return false,
    }
    if paired {
        deferred.push((item, to));
        // A player in a monster shape can run a give_prog that changes who is
        // in the room before the next item of a multi-item `give` is resolved.
        let shaped = game.world().character(to).is_some_and(|c| c.is_shape());
        if shaped {
            match hands.flush(game) {
                Outcome::Written => announce_player_gifts(game, who, deferred),
                Outcome::Refused => {
                    deferred.clear();
                    game.tell(
                        who,
                        "You cannot give that right now, so nothing changed hands.\n\r",
                    );
                    return false;
                }
                Outcome::Recovering => {
                    deferred.clear();
                    return false;
                }
            }
        }
        return true;
    }
    let act = |text| act(text).with(item);
    game.act(&act("$n gives $p to $N.").hidden(), To::Room);
    game.act(&act("$n gives you $p."), To::Other);
    game.act(&act("You give $p to $N"), To::Actor);
    game.has_got(to, who, Gift::Thing(item));
    true
}

/// Who is meant, if they may have this, whatever they can carry.
fn may_go_to(
    game: &impl Telling,
    who: CharacterId,
    item: ItemId,
    to: Wanted<'_>,
) -> Result<CharacterId, Line<'static>> {
    let refused = |text: &'static str| Err(Line::from(text));
    if !can_let_go(game, who, item) {
        return refused("You can't let go of it, it must be CURSED!\n\r");
    }
    let Some(to) = find::person(game, who, to, People::Here) else {
        return refused("No one by that name around here.\n\r");
    };
    let world = game.world();
    if world.is_a_pool(to) {
        return refused("You can't give anything to that.\n\r");
    }
    if to == who {
        return refused("Ok.\n\r");
    }
    let level = world.item(item).map_or(0, |is| is.level);
    if level >= POWERFUL && i64::from(world.level_of(to)) < level - BELOW {
        let text = b"That person can't use an object of that much power.\n\r";
        return Err(Line::Colored(text));
    }
    Ok(to)
}
