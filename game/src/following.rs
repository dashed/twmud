//! What people read when somebody goes with somebody else, or no longer does. Who follows whom is
//! the world's: [`World::follow`](crate::world::live::World::follow).

use crate::effects::change::{Change, On};
use crate::effects::lasting::{Effect, Form, Lasts};
use crate::skills::Skill;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::AffectFlags;
use crate::world::live::{CannotFollow, CharacterId, Charm, World};

mod commands;
mod orders;

pub(crate) use commands::NO_PLACE;
pub use commands::{follow, group, has_place, has_place_for_more, lose, split};
pub use orders::{Obeying, order};

/// They go their own way from now on: `stop_follower` in spell_parser.c. Nothing happens if they
/// do already.
pub fn stop(game: &mut impl Stage, who: CharacterId) {
    let Some(leader) = game.world().leader(who) else {
        return;
    };
    let say = |text: &'static str| Act::new(text, who).towards(leader);
    let flags = game.world().flags_of(who).unwrap_or_default().affected;
    if flags.has(AffectFlags::CHARM) {
        is_free(game, who, leader);
    } else {
        game.act(&say("You stop following $N."), To::Actor);
        if !game.world().rank(who).stealthy {
            game.act(&say("$n stops following $N."), To::Room);
            game.act(&say("$n stops following you."), To::Other);
        }
    }
    game.world_mut().stop_following(who);
}

/// What the three sides read when a charm is over by which somebody has followed this leader.
pub fn is_free(game: &mut impl Stage, who: CharacterId, leader: CharacterId) {
    let say = |text: &'static str| Act::new(text, who).towards(leader);
    game.act(&say("You no longer follow $N!"), To::Actor);
    game.act(&say("$n no longer follows $N!"), To::Room);
    game.act(&say("$n no longer follows you!"), To::Other);
}

/// How somebody begins to follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    Openly,
    /// Only they read of it: `shadow`.
    Shadowing,
}

/// They follow this leader from now on, and nobody else, and are in no group: `add_follower` in
/// spell_parser.c. If that cannot be, nobody reads anything, and all stays as it was.
pub fn begin(
    game: &mut impl Stage,
    who: CharacterId,
    leader: CharacterId,
    manner: Manner,
) -> Result<(), CannotFollow> {
    game.world().may_follow(who, leader)?;
    goes_with(game, who, leader, manner, |world| {
        world.follow(who, leader).map(|_| ())
    })
}

/// They follow this leader from now on and do what that one says, as after a spell or a skill, which
/// tames a monster as well. If that cannot be, nobody reads anything, and all stays as it was.
pub fn charm(
    game: &mut impl Stage,
    who: CharacterId,
    leader: CharacterId,
    charm: Charm,
) -> Result<(), CannotFollow> {
    game.world().may_charm(who, leader)?;
    goes_with(game, who, leader, Manner::Openly, |world| {
        world.charm(who, leader, charm)?;
        world.becomes_tame(who, charm);
        Ok(())
    })
}

/// The same for a monster that somebody has paid for, or that has come out of a lamp. It is as wild as it was.
pub fn is_sold(
    game: &mut impl Stage,
    who: CharacterId,
    leader: CharacterId,
) -> Result<(), CannotFollow> {
    game.world().may_charm(who, leader)?;
    goes_with(game, who, leader, Manner::Openly, |world| {
        world.charm(who, leader, Charm::ForGood).map(|_| ())
    })
}

/// `binds` has them follow this leader, and before that they leave whoever is with them now.
fn goes_with(
    game: &mut impl Stage,
    who: CharacterId,
    leader: CharacterId,
    manner: Manner,
    binds: impl FnOnce(&mut World) -> Result<(), CannotFollow>,
) -> Result<(), CannotFollow> {
    stop(game, who);
    lead_nobody(game, who);
    binds(game.world_mut())?;
    tell_of(game, who, leader, manner);
    Ok(())
}

/// Whoever follows somebody leads no group, and those who were in theirs read that it is over.
fn lead_nobody(game: &mut impl Stage, who: CharacterId) {
    for companion in game.world().companions(who) {
        leave_group(game, companion, who);
    }
}

/// They are no longer in the group of this leader, and follow whom they followed: `leave_group` in
/// spell_parser.c.
fn leave_group(game: &mut impl Stage, who: CharacterId, leader: CharacterId) {
    let say = |text: &'static str, actor, other| Act::new(text, actor).towards(other);
    let all = "$n has been kicked out of $N's group!";
    game.act(&say(all, who, leader), To::Room);
    let text = "You are no longer a member of $N's group!";
    game.act(&say(text, who, leader), To::Actor);
    let text = "$N is no longer in your group!";
    game.act(&say(text, leader, who), To::Actor);
    game.world_mut().put_out(who);
}

/// What everybody reads of a monster that belongs to another one and has just come into the game: it
/// follows that one already.
pub fn is_seen_to_follow(game: &mut impl Stage, who: CharacterId, leader: CharacterId) {
    tell_of(game, who, leader, Manner::Openly);
}

fn tell_of(game: &mut impl Stage, who: CharacterId, leader: CharacterId, manner: Manner) {
    let say = |text: &'static str| Act::new(text, who).towards(leader);
    match manner {
        Manner::Shadowing => game.act(&say("You start shadowing $N."), To::Actor),
        Manner::Openly => {
            game.act(&say("You now follow $N."), To::Actor);
            if !game.world().rank(who).stealthy {
                game.act(&say("$n starts following you.").hidden(), To::Other);
                game.act(&say("$n now follows $N.").hidden(), To::Room);
            }
        }
    }
}

/// They follow nobody any more, and nobody follows them: `die_follower`. This comes before somebody
/// leaves the world, whose followers would else be free without a word.
pub fn part(game: &mut impl Stage, who: CharacterId) {
    stop_in_order(game, who, |_| {});
}

/// When the leader loses their link or takes a new shape, stop_all_followers
/// visits the newest character first. Handles of one world are in arrival order.
pub fn stop_all(game: &mut impl Stage, who: CharacterId) {
    stop_in_order(game, who, |all| {
        all.sort_unstable_by_key(|id| std::cmp::Reverse(*id));
    });
}

fn stop_in_order(
    game: &mut impl Stage,
    who: CharacterId,
    order: impl FnOnce(&mut [CharacterId]),
) {
    stop(game, who);
    let mut followers: Vec<_> = game.world().followers(who).collect();
    order(&mut followers);
    for follower in followers {
        stop(game, follower);
    }
}

/// How a spell or a skill holds somebody whom it has charmed: for as long as the leader has the mana
/// that it costs each hour, and is near: `MakeCharmed` in magic.c. `bonus` is what helps the other one
/// to shake it off.
pub fn by_magic(
    world: &World,
    who: CharacterId,
    leader: CharacterId,
    with: Skill,
    bonus: i32,
) -> Option<Charm> {
    let level = |who| Some(i32::from(world.character(who)?.life().level()));
    let mind = i32::from(world.abilities_of(who)?.intelligence());
    Some(Charm::While(Effect {
        of: with.number() as i16,
        left: ((level(leader)? - mind) / 2).max(2) as i16,
        change: Change {
            on: On::Nothing.number(),
            by: 0,
            flags: 0,
        },
        lasts: Lasts::Mana {
            cost: (level(who)? + 2) / 3,
            form: Form::Unchanged,
        },
        bonus,
        caster: Some(leader),
    }))
}
