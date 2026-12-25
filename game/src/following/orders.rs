//! `order`: somebody has another one do something.
//!
//! Whoever is told to do it does it as if they had typed it: the line goes through
//! [`interpret`](crate::commands::interpret) for them, which asks what they may use. A god who is in
//! them lends them nothing for that.

use crate::commands::{Whose, halves};
use crate::find::{self, People, Wanted};
use crate::sounds::{is_deaf, silence};
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::live::{CharacterId, Kind};

/// What an order needs besides telling and the world.
pub trait Obeying: Stage {
    /// Somebody does what this line says, or is told why not, as [`interpret`] has it. Nothing happens
    /// if they are gone. `whose` line it is says whose rights count.
    ///
    /// [`interpret`]: crate::commands::interpret
    fn does(&mut self, who: CharacterId, line: &[u8], whose: Whose);
}

/// Somebody types `order` and this behind it: `do_order` in act.offensive.c.
pub fn order(game: &mut impl Obeying, who: CharacterId, argument: &[u8]) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let (name, line) = halves(argument);
    if name.is_empty() || line.is_empty() {
        return game.tell(who, "Order who to do what?\n\r");
    }
    let other = find::person(game, who, Wanted::read(name), People::Here);
    let to_all = [&b"follower"[..], b"followers"];
    let to_all = to_all.iter().any(|all| name.eq_ignore_ascii_case(all));
    if other.is_none() && !to_all {
        return game.tell(who, "That person isn't here.\n\r");
    }
    if other == Some(who) {
        let text = "You obviously suffer from Multiple Personality Disorder.\n\r";
        return game.tell(who, text);
    }
    if game.world().is_charmed(who) {
        let text = "Your superior would not approve of you giving orders.\n\r";
        return game.tell(who, text);
    }
    match other {
        Some(other) => to_one(game, who, other, line),
        None => to_followers(game, who, line),
    }
}

fn to_one(game: &mut impl Obeying, who: CharacterId, other: CharacterId, line: &[u8]) {
    let world = game.world();
    if is_deaf(world, other) {
        return;
    }
    let is_player = |who| {
        world
            .character(who)
            .is_some_and(|is| is.kind() == Kind::Player)
    };
    if is_player(who) && is_player(other) {
        return game.tell(who, "You can't just go ordering other people around!\n\r");
    }
    let text = Phrase::from("$N orders you to '").words(line).then("'");
    game.act(&Act::new(text, other).towards(who), To::Actor);
    let text = "$n gives $N an order.";
    game.act(&Act::new(text, who).towards(other), To::Room);
    if game.world().obeys(other) != Some(who) {
        return game.act(&Act::new("$n has an indifferent look.", other), To::Room);
    }
    game.tell(who, "Ok.\n\r");
    game.does(other, line, Whose::HANDED_ON);
}

/// To all monsters in the room that obey. What one does can take away the next, or end whom they
/// follow.
fn to_followers(game: &mut impl Obeying, who: CharacterId, line: &[u8]) {
    let text = Phrase::from("$n issues the order '").words(line).then("'.");
    game.act(&Act::new(text, who), To::Room);
    let room = game.world().room_of(who);
    let followers: Vec<_> = game.world().followers(who).collect();
    let mut anybody = false;
    for one in followers {
        let world = game.world();
        let is = world.character(one).map(|is| is.kind());
        let is_monster = matches!(is, Some(Kind::Monster(_)));
        if is_monster && world.obeys(one) == Some(who) && world.room_of(one) == room {
            anybody = true;
            game.does(one, line, Whose::HANDED_ON);
        }
    }
    let text = match anybody {
        true => "Ok.\n\r",
        false => "Nobody here is a loyal subject of yours!\n\r",
    };
    game.tell(who, text);
}
