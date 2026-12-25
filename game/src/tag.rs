//! The game of tag: `do_tag` in act.other.c. Whoever is it says so to all who look at them, recovers less,
//! and cannot rent.

use crate::commands::first_that_counts;
use crate::find::{self, People, Wanted};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::MonsterFlags;
use crate::world::live::{CharacterId, World};
use crate::world::trust::SAINT;

/// Whether they are the one who has to tag somebody else.
pub fn is_it(world: &World, who: CharacterId) -> bool {
    let is = world.character(who);
    is.is_some_and(|is| is.traits().flags.has(MonsterFlags::IT))
}

/// Somebody types `tag` and a name behind it. A saint can begin a game. A god who tags whoever is it ends
/// the game for them.
pub fn tag(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if !is_it(game.world(), who) && game.world().rank(who).trust < SAINT {
        let text = "You can't tag someone unless you're it, Bozo!\n\r";
        return game.tell(who, text);
    }
    let (name, _) = first_that_counts(argument);
    let wanted = Wanted::read(&name);
    let Some(other) = find::person(game, who, wanted, People::HereOrInTheWorld) else {
        let text = "You can't seem to find anyone like that in the game!\n\r";
        return game.tell(who, text);
    };
    if other == who {
        let text = "Whoopee!  You tag yourself!  You are still IT!\n\r";
        return game.tell(who, text);
    }
    if game.world().room_of(other) != game.world().room_of(who) {
        let text = "You have to catch someone before you can tag them!\n\r";
        return game.tell(who, text);
    }
    let was_it = is_it(game.world(), other);
    let world = game.world_mut();
    world.leaves_off(who, MonsterFlags::IT);
    match was_it {
        true => world.leaves_off(other, MonsterFlags::IT),
        false => {
            world.takes_on(other, MonsterFlags::IT);
        }
    }
    let about = |text: &'static str| Act::new(text, who).towards(other);
    let seen = about("$n tags $N and yells 'You're IT!' with insane glee.");
    // It is not for the one who is tagged.
    game.act(&seen, To::Room);
    game.act(&about("You tag $N and yell 'You're it!'."), To::Actor);
}
