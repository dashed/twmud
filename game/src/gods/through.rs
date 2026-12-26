//! Acting through others: `force` and `switch`, which are in act.wizard.c. The way back is
//! [`shapes::come_back`](crate::shapes::come_back).

use super::whom::{Deed, Force, ForceAll, Right, Switch, right};
use crate::commands::{Group, Groups, Whose, halves, whole};
use crate::find::{self, People, Wanted, unseen};
use crate::following::Obeying;
use crate::sight::can_see;
use crate::telling::{Act, Attention, Phrase, Stage, Telling, To};
use crate::world::live::{CharacterId, World};

pub(super) fn has(world: &World, who: CharacterId, group: Group) -> bool {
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
    game.does(right.to(), line, Whose::HANDED_ON);
}

/// A god goes on in the body of a monster: `do_switch`.
pub fn switch(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let is_own = world.character(who).is_some_and(|is| is.player().is_some());
    if !is_own || game.attention(who) == Attention::Away {
        return;
    }
    let typed = whole(argument);
    if typed.is_empty() {
        return game.tell(who, "Switch with who?\n\r");
    }
    // In the room also one whom the god does not see.
    let wanted = Wanted::read(typed);
    let here = world.room_of(who);
    let here = here.and_then(|room| unseen::person_in(world, room, wanted));
    let found = here.or_else(|| find::person(game, who, wanted, People::HereOrInTheWorld));
    let Some(other) = found else {
        return game.tell(who, "They aren't here.\n\r");
    };
    if other == who {
        let text = "He he he... We are jolly funny today, eh?\n\r";
        return game.tell(who, text);
    }
    let all = game.world().listeners();
    if all.listener(who).is_some() || all.heard_by(who).is_some() {
        return game.tell(who, "Switch has been temporarily disabled.\n\r");
    }
    let world = game.world_mut();
    let is_a_player = world
        .character(other)
        .is_some_and(|is| is.player().is_some());
    let is_free = !is_a_player && world.player_in(other).is_none();
    let right = right::<Switch>(world, who, other).ok().filter(|_| is_free);
    if right.is_none_or(|right| world.borrow(right.by(), right.to()).is_err()) {
        let text = "You can't do that, the body is already in use!\n\r";
        return game.tell(who, text);
    }
    // They read it where they are now.
    game.tell(other, "Ok.\n\r");
}
