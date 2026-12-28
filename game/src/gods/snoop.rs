//! `snoop`: a god listens to somebody. The command is in act.wizard.c, and what passes the texts on is in
//! comm.c. Who listens to whom is in [`Listeners`], for as long as both are in the world and connected.

use super::whom::{Above, Right, Snoop, right};
use crate::commands::whole;
use crate::find::{self, People, Wanted};
use crate::player::MOST_TRUST;
use crate::telling::{Act, Attention, Stage, Telling, To};
use crate::world::live::{CannotListen, CharacterId, Listeners, World};

/// A god reads what somebody else reads and types from now on, or nobody else's: `do_snoop`.
pub fn snoop(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let is_own = |world: &World| world.character(who).is_some_and(|is| is.player().is_some());
    if !is_own(game.world()) || game.attention(who) == Attention::Away {
        return;
    }
    let typed = whole(argument);
    if typed.is_empty() {
        let heard = game.world().listeners().heard_by(who);
        let world = game.world();
        let body = heard.and_then(|heard| world.character(world.body_of(heard)));
        let text = match body.map(|is| is.about().short_description.as_bytes()) {
            Some(name) => [b"You are snooping: ", name, b"\n\r"].concat(),
            None => b"You aren't nosy right now\n\r".to_vec(),
        };
        return game.tell(who, &text);
    }
    let found = find::person(game, who, Wanted::read(typed), People::HereOrInTheWorld);
    let Some(other) = found else {
        return game.tell(who, "No such person around.\n\r");
    };
    if game.attention(other) == Attention::Away {
        return game.tell(who, "There's no link.. nothing to snoop.\n\r");
    }
    if other == who {
        game.tell(who, "Ok, you just snoop yourself.\n\r");
        return game.world_mut().listeners_mut().stop(who);
    }
    let theirs = game.world().who_is(other);
    if game.world().listeners().listener(theirs).is_some() {
        return game.tell(who, "Busy already. \n\r");
    }
    let Ok(right) = right::<Snoop>(game.world(), who, other) else {
        return game.tell(who, "You failed.\n\r");
    };
    match listens(game.world_mut().listeners_mut(), &right, theirs) {
        Err(CannotListen::Busy) => game.tell(who, "Busy already. \n\r"),
        Err(CannotListen::Circle) => {
            game.tell(who, "What you read comes to them already.\n\r");
        }
        Ok(()) => {
            game.tell(who, "Ok. \n\r");
            let player = game.world().player_of(theirs);
            if player.is_some_and(|player| player.rank.trust == MOST_TRUST) {
                let act = Act::new("$n started snooping you.", who).towards(other);
                game.act(&act, To::Other);
            }
        }
    }
}

/// To the player who is in that body.
fn listens(
    all: &mut Listeners,
    right: &Right<Snoop>,
    theirs: CharacterId,
) -> Result<(), CannotListen> {
    all.begin(right.by(), theirs)
}

/// They read or have typed this, and so whoever listens to them reads it, too. Whoever may not listen
/// to them any more is told so instead, and listens to nobody: `tell_listener`.
pub fn is_overheard(game: &mut impl Stage, who: CharacterId, text: &[u8]) {
    let own = game.world().who_is(who);
    let Some(god) = game.world().listeners().listener(own) else {
        return;
    };
    let by = game.world().body_of(god);
    match right::<Snoop>(game.world(), by, who) {
        Ok(right) => game.send(right.by(), &[b"% ", text].concat()),
        Err(Above) => {
            game.world_mut().listeners_mut().stop(god);
            game.send(by, b"You may not listen to them any more.\n\r");
        }
    }
}

/// Whoever leaves the world or loses the link has no part in it any more: `forget_snooping`.
pub fn is_gone(game: &mut impl Stage, who: CharacterId) {
    let own = game.world().who_is(who);
    if let Some(god) = game.world_mut().listeners_mut().leaves(own) {
        let by = game.world().body_of(god);
        game.tell(by, "Your victim is no longer among us.\n\r");
    }
}
