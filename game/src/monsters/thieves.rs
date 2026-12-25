//! Monsters that take gold out of the wallets of players: `thief` in spec_mobs.c.

use crate::random::Random;
use crate::spells::harm::LAST_MORTAL;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::money::{MOST, Purse};
use crate::world::live::{CharacterId, Gone, Kind};
use rules::position::Position;

use super::Procedure;

/// It has a turn, or a round of its fight, in which it steals nothing.
pub(super) fn turn(scene: &mut impl Stage, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let is = world.character(who).ok_or(Gone)?;
    let stands = is.life().position().number() == Position::Standing as i8;
    if !stands || !world.is_awake(who) {
        return Ok(Procedure::GoesOn(here));
    }
    let around = world.room_of(who).map(|room| world.people(room).collect());
    let around: Vec<CharacterId> = around.unwrap_or_default();
    for victim in around {
        if has_a_wallet(scene, victim) && scene.random().number(1, 5) == 1 {
            steals(scene, who, victim);
            return Ok(Procedure::Everything(here));
        }
    }
    Ok(Procedure::GoesOn(here))
}

/// Players in their own body, and no gods.
fn has_a_wallet(scene: &impl Stage, who: CharacterId) -> bool {
    let is = scene.world().character(who);
    is.is_some_and(|is| {
        is.kind() == Kind::Player && !is.player().is_some_and(|player| player.is_god())
    })
}

/// `npc_steal`. Up to a tenth of what they have, or as much as it has room for. Whoever is awake may notice
/// it, and has all of it still.
fn steals(scene: &mut impl Stage, who: CharacterId, victim: CharacterId) {
    let world = scene.world();
    let level = |who| world.character(who).map_or(0, |is| is.life().level());
    let own_level = level(who);
    if level(victim) > LAST_MORTAL {
        return;
    }
    if world.is_awake(victim) && scene.random().number(0, own_level.into()) == 0 {
        let act = |text| Act::new(text, who).towards(victim);
        let notices = act("You discover that $n has $s hands in your wallet.");
        scene.act(&notices, To::Other);
        scene.act(&act("$n tries to steal gold from $N.").hidden(), To::Room);
        return;
    }
    let percent = i64::from(scene.random().number(1, 10));
    let [own, theirs] = [who, victim].map(Purse::Hand);
    let world = scene.world_mut();
    let has = |purse| world.gold_in(purse).unwrap_or_default();
    let room = i64::from(MOST) - has(own);
    let coins = (has(theirs) * percent / 100).min(room);
    let paid = world.pay(theirs, own, u32::try_from(coins).unwrap_or_default());
    debug_assert_eq!(paid, Ok(()), "they have it, and there is room for it");
}
