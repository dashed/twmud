//! Acting through others: `force`, which is in act.wizard.c.

use super::whom::{Deed, Force, ForceAll, Right, right};
use crate::commands::{Group, Groups, halves};
use crate::find::{self, People, Wanted};
use crate::following::Obeying;
use crate::sight::can_see;
use crate::telling::{Act, Attention, Phrase, Telling, To};
use crate::world::live::{CharacterId, World};

fn has(world: &World, who: CharacterId, group: Group) -> bool {
    let player = world.character(who).and_then(|is| is.player());
    player.is_some_and(|player| Groups(player.rank.god.commands.into()).has(group))
}

const NO: &str = "Oh no you don't!!\n\r";

/// Somebody does what a god says, as if they had typed it themselves: `do_force`.
pub fn force(game: &mut impl Obeying, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let (name, line) = halves(argument);
    if name.is_empty() || line.is_empty() {
        return game.tell(who, "Who do you wish to force to do what?\n\r");
    }
    if line.starts_with(b"!") {
        return game.tell(who, "You can't force someone to do that!\n\r");
    }
    if name.eq_ignore_ascii_case(b"room") {
        // From the newest to the oldest. Any of them may be gone, or elsewhere, by what another one did.
        let all: Vec<_> = world.characters().map(|(other, _)| other).collect();
        for other in all {
            let world = game.world();
            let here = world.room_of(who);
            if here.is_none() || world.room_of(other) != here || !can_see(game, who, other) {
                continue;
            }
            if let Ok(right) = right::<ForceAll>(game.world(), who, other) {
                has_to(game, right, line);
            }
        }
        return game.tell(who, "Ok.\n\r");
    }
    if name.eq_ignore_ascii_case(b"all") {
        if !has(world, who, Group::System) {
            return game.tell(who, NO);
        }
        // By their own bodies: whoever takes another one is still meant.
        let all: Vec<_> = game.playing();
        let all: Vec<_> = all
            .into_iter()
            .map(|one| game.world().who_is(one))
            .collect();
        for own in all {
            let other = game.world().body_of(own);
            if other == who || game.attention(other) == Attention::Away {
                continue;
            }
            if let Ok(right) = right::<ForceAll>(game.world(), who, other) {
                has_to(game, right, line);
            }
        }
        return game.tell(who, "Ok.\n\r");
    }
    let found = find::person(game, who, Wanted::read(name), People::HereOrInTheWorld);
    let Some(other) = found else {
        return game.tell(who, "No-one by that name here..\n\r");
    };
    let world = game.world();
    let is_player = world
        .character(other)
        .is_some_and(|is| is.player().is_some());
    match right::<Force>(world, who, other) {
        Ok(right) if !is_player || has(world, who, Group::Snoop) => {
            let text = orders(line);
            game.act(&Act::new(text, who).towards(other), To::Other);
            game.tell(who, "Ok.\n\r");
            obeys(game, right, line);
        }
        _ => game.tell(who, NO),
    }
}

fn orders(line: &[u8]) -> Phrase {
    Phrase::from("$n has forced you to '")
        .words(line)
        .then("'.")
}

/// They read of it, and do it.
fn has_to(game: &mut impl Obeying, right: Right<ForceAll>, line: &[u8]) {
    let act = Act::new(orders(line), right.by()).towards(right.to());
    game.act(&act, To::Other);
    obeys(game, right, line);
}

fn obeys(game: &mut impl Obeying, right: Right<impl Deed>, line: &[u8]) {
    game.does(right.to(), line);
}
