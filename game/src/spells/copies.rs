//! `clone`: another thing like one that somebody has, or none at all. It takes nearly all of the
//! caster, and some of their health for good: `spell_clone` in magic.c.

use super::working::{Magic, Working, reads};
use crate::channels::log::all_gods_read;
use crate::newcomers;
use crate::random::Random;
use crate::recovery::body;
use crate::telling::{Act, Telling, To};
use crate::world::flags::MonsterFlags;
use crate::world::live::{CharacterId, ItemId, Place};
use rules::life::Living;

/// Nobody clones who has no more constitution than this.
const TOO_WEAK: u8 = 3;

pub(super) fn copy(stage: &mut impl Magic, working: &Working, item: ItemId) {
    let caster = working.caster;
    if let Err(why) = may_copy(stage, caster) {
        return reads(stage, caster, why);
    }
    let world = stage.world();
    // What is of no kind has no limit.
    let count = world
        .item(item)
        .and_then(|of| world.item_count(of.number()));
    let chance = count.map_or(RARELY, |count| chance(count.limit, count.all()));
    let is_carried = matches!(world.place(item), Some(Place::Carried(_)));

    let world = stage.world_mut();
    let lives = world.has_hit_points(caster, Living::nearest(1, 1));
    debug_assert!(lives, "the dead cast nothing");
    let mana = world
        .character(caster)
        .map_or(0, |is| is.energy().mana().into());
    world.pay_mana(caster, mana - 1);
    world.weakens(caster);

    let act = |text| Act::new(text, caster).with(item).hidden();
    if stage.random().number(1, 100) > chance {
        let text = "$n takes out some twine and bubble gum and destroys $p!";
        stage.act(&act(text), To::Room);
        stage.act(&act("You fail to clone $p and destroy it!"), To::Actor);
        if !is_carried {
            // The server says so of whatever lies on the floor.
            all_gods_read(stage, "this object is not carried by anyone");
        }
        stage.world_mut().remove_item(item);
        return;
    }
    let made = newcomers::copy(item, Place::Carried(caster), &mut stage.parts());
    debug_assert!(made.is_ok(), "both of them are there");
    let text = "Out of twine and bubble gum, $n duplicates $p!";
    stage.act(&act(text), To::Room);
    stage.act(&act("You clone $p!"), To::Actor);
}

fn may_copy(stage: &impl Magic, caster: CharacterId) -> Result<(), &'static str> {
    let Some(is) = stage.world().character(caster) else {
        return Err("");
    };
    if is.traits().flags.has(MonsterFlags::POLYSELF) {
        return Err("This spell can't be cast while polied.\n\r");
    }
    let has = (is.life().hit_points(), is.energy().mana());
    let Some(body) = body(stage, caster, stage.now()) else {
        return Err("");
    };
    if has.0 < body.most_hit_points() || has.1 < body.most_mana() {
        return Err("You must be at full health for this spell.\n\r");
    }
    if body.constitution <= TOO_WEAK {
        return Err("You aren't healthy enough for this spell.\n\r");
    }
    Ok(())
}

/// In a hundred, for what has no limit or is there too often already.
const RARELY: i32 = 5;

/// How likely it goes well, in a hundred: the more of the kind may still come into the game, the
/// better.
fn chance(limit: i32, all: i32) -> i32 {
    const FOR_WHAT_COMES_ONCE: i32 = 25;
    const AT_BEST: i64 = 70;
    match limit {
        1 => FOR_WHAT_COMES_ONCE,
        _ if limit < all || limit < 1 => RARELY,
        _ => (i64::from(limit - all) * AT_BEST / i64::from(limit)) as i32,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// With any limit, and any number of things, it is a chance in a hundred and never a certain one.
    #[kani::proof]
    fn every_chance_is_one_in_a_hundred() {
        let (limit, all): (i32, i32) = (kani::any(), kani::any());
        kani::assume(all >= 0);
        let is = chance(limit, all);
        assert!((0..=70).contains(&is));
        kani::cover!(is == 0, "as many as there may be");
        kani::cover!(is > 60, "few of many");
        kani::cover!(limit < all, "too many");
    }
}
