//! What people read when somebody goes with somebody else, or no longer does. Who follows whom is
//! the world's: [`World::follow`](crate::world::live::World::follow).

use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::AffectFlags;
use crate::world::live::CharacterId;

/// They go their own way from now on: `stop_follower` in spell_parser.c. Nothing happens if they
/// do already.
pub fn stop(game: &mut impl Stage, who: CharacterId) {
    let Some(leader) = game.world().leader(who) else {
        return;
    };
    let say = |text: &'static str| Act::new(text, who).towards(leader);
    let flags = game.world().flags_of(who).unwrap_or_default().affected;
    if flags.has(AffectFlags::CHARM) {
        game.act(&say("You no longer follow $N!"), To::Actor);
        game.act(&say("$n no longer follows $N!"), To::Room);
        game.act(&say("$n no longer follows you!"), To::Other);
    } else {
        game.act(&say("You stop following $N."), To::Actor);
        if !game.rank(who).stealthy {
            game.act(&say("$n stops following $N."), To::Room);
            game.act(&say("$n stops following you."), To::Other);
        }
    }
    game.world_mut().stop_following(who);
}
