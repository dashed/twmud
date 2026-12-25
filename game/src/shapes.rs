//! What people read when somebody changes from one body to another. What becomes of the two is the
//! world's: [`World::take_shape`](crate::world::live::World::take_shape) and
//! [`World::come_back`](crate::world::live::World::come_back).

use crate::calendar::UnixTime;
use crate::player::saving::{Saving, save};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CannotChange, CharacterId, Kind};
use crate::world::number::MonsterNumber;
use crate::{fight, following};

/// What a shifter melts into, and what they heal in: `VMOB_68` and `VMOB_69` in vnum_mob.h.
const POOL: MonsterNumber = MonsterNumber(29901);
const COCOON: MonsterNumber = MonsterNumber(29902);

/// What is read when somebody goes back into their own body out of this one.
struct Words {
    own: &'static str,
    /// Of whoever can see the shape. `$N` is the one who had it, and they read it too.
    others: &'static str,
}

const fn words(shape: Kind) -> Words {
    match shape {
        Kind::Monster(POOL) => Words {
            own: "You solidify and return to your original form.\n\r",
            others: "$n begins to stir and solidify, reforming as $N.",
        },
        Kind::Monster(COCOON) => Words {
            own: "You come out of your regenerative cocoon.\n\r",
            others: "$n liquifies and shifts, reforming as $N.",
        },
        _ => Words {
            own: "You return to your original form.\n\r",
            others: "$n turns liquid, and reforms as $N",
        },
    }
}

/// Whoever acts in a body that is not their own goes back into that: `do_return`. A shape is gone
/// then, and nobody follows it, or it somebody, any more. Nothing happens in a monster that nobody
/// is in.
pub fn come_back(game: &mut impl Saving, body: CharacterId, now: UnixTime) {
    let Some(is) = game.world().character(body) else {
        return;
    };
    let words = words(is.kind());
    if is.is_shape() {
        following::part(game, body);
    }
    let mut returned = match game.world_mut().steps_out(body, now) {
        Ok(returned) => returned,
        Err(CannotChange::AtHome) => return game.tell(body, "Arglebargle, glop-glyf!?!\n\r"),
        // The dead come back in another way: fight::death.
        Err(_) => return,
    };
    let own = returned.body;
    game.tell(own, words.own);
    if let Some(entered) = returned.entered.take() {
        game.arrived(entered);
    }
    let shape = returned.shape();
    if let Some(shape) = shape {
        let act = Act::new(words.others, shape).towards(own).hidden();
        game.act(&act, To::Room);
        fights_go_along(game, shape, own);
    }
    let _ = game.world_mut().shape_ends(returned);
    if shape.is_some() {
        save(game, own, false);
    }
}

/// Somebody goes on fighting in another body, and whoever fights them fights that one, from the newest
/// in the game to the oldest: `trans_fights`.
fn fights_go_along(game: &mut impl Stage, from: CharacterId, to: CharacterId) {
    if let Some(whom) = game.world().opponent(from) {
        fight::stop(game, from);
        fight::begin(game, to, whom);
    }
    for who in game.world().attackers_by_age(from) {
        fight::stop(game, who);
        fight::begin(game, who, to);
    }
}
