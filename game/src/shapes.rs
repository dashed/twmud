//! What people read when somebody changes from one body to another, and what a new shape is like. What
//! becomes of the two bodies is the world's:
//! [`World::take_shape`](crate::world::live::World::take_shape) and
//! [`World::come_back`](crate::world::live::World::come_back).

use crate::calendar::UnixTime;
use crate::leaving::{self, Leaver};
use crate::monsters::procedures::{self, Compiled};
use crate::movement::come_into;
use crate::player::saving::{Kept, Saving, save};
use crate::pulse::ROUND;
use crate::recovery;
use crate::sight::View;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{Back, Built, CannotChange, CharacterId, Energy, Store, Taking, World};
use crate::world::number::MonsterNumber;
use crate::zones::{self, Sweeps};
use crate::{fight, following};

mod kinds;
mod shifter;
mod still;

pub use kinds::Polymorph;
pub(crate) use shifter::{Guise, NO_SUCH_BODY, becomes, shifts_into};
pub use still::{Still, regenerates};

/// What a shifter melts into, and what they heal in: `VMOB_68` and `VMOB_69` in vnum_mob.h.
pub(crate) const POOL: MonsterNumber = MonsterNumber(29901);
pub(crate) const COCOON: MonsterNumber = MonsterNumber(29902);

/// What is read when somebody goes back into their own body out of this one.
struct Words {
    own: &'static str,
    /// Of whoever can see the shape. `$N` is the one who had it, and they read it too.
    others: &'static str,
}

fn words(world: &World, body: CharacterId) -> Option<Words> {
    world.character(body)?;
    Some(match procedures::of(world, body) {
        Some(Compiled::LiquidProc) => Words {
            own: "You solidify and return to your original form.\n\r",
            others: "$n begins to stir and solidify, reforming as $N.",
        },
        Some(Compiled::CocoonProc) => Words {
            own: "You come out of your regenerative cocoon.\n\r",
            others: "$n liquifies and shifts, reforming as $N.",
        },
        _ => Words {
            own: "You return to your original form.\n\r",
            others: "$n turns liquid, and reforms as $N",
        },
    })
}

/// Somebody who is connected and in their own body takes the shape of a monster that was just made and
/// is nowhere yet: `spell_poly_self`. They have the most hit points, mana and movement that either
/// body has. Whoever cannot stays as they are, and the monster where it was.
pub fn polymorph(
    game: &mut (impl Stage + Sweeps),
    own: CharacterId,
    monster: CharacterId,
    into: Polymorph,
    now: UnixTime,
) -> Result<(), CannotChange> {
    let world = game.world();
    world.can_go_into(own, monster)?;
    changes_into(game, own, monster, |game, store| {
        let world = game.world();
        let level = i32::from(world.level_of(own));
        let most_in_a_tree = f64::from(world.most_hit_points(own, now)) * 0.75;
        let tree = Tree::of(level, most_in_a_tree as i32);
        let tree = into.is_a_tree().then_some(tree);

        following::stop_all(game, own);
        stands_by(game, monster, own);
        let taking = game.world_mut().steps_in(own, monster, store, now)?;
        let act = |text| Act::new(text, own).towards(monster).hidden();
        game.act(&act("$n polymorphs into $N"), To::Room);
        game.act(&act("You polymorph into $N"), To::Actor);

        let built = better_of_both(game, own, monster, tree, now);
        let built = built.map(|mut built| {
            built.numbers.born = now.0 - into.age();
            built
        });
        Ok((taking, built))
    })
}

/// The new shape stands in the old room before the store wakes. The
/// player and the room have seen the change, and the old body has left
/// before anyone arrives in that room in the course of the reset.
fn changes_into<G: Stage + Sweeps>(
    game: &mut G,
    own: CharacterId,
    shape: CharacterId,
    change: impl FnOnce(&mut G, Store) -> Result<(Taking, Option<Built>), CannotChange>,
) -> Result<(), CannotChange> {
    let (taking, built) = match game.world().store_for(own) {
        Ok(store) => change(game, store)?,
        Err((zone, store)) => game
            .as_it_wakes(zone, |game| {
                let ready = change(game, store);
                if ready.is_ok() {
                    game.world_mut().leave(own);
                }
                ready
            })
            .ok_or(CannotChange::Asleep(zone))??,
    };
    let shaped = game.world_mut().shape_begins(taking, built);
    if let Some(entered) = shaped.entered {
        game.arrived(entered);
    }
    game.world_mut().holds_back(shape, 2 * ROUND);
    Ok(())
}

/// A monster that was made just now for somebody who did not take its shape.
pub(crate) fn is_not_needed(game: &mut impl Stage, monster: CharacterId) {
    let gone = leaving::leaves(game, Leaver::Monster(monster));
    debug_assert!(
        gone.is_ok(),
        "the new monster is still there and has nothing"
    );
}

/// The new monster comes into the room of whoever takes its shape.
pub(crate) fn stands_by(game: &mut (impl Stage + Sweeps), monster: CharacterId, own: CharacterId) {
    if let Some(room) = game.world().room_of(own) {
        let came = come_into(game, monster, room);
        debug_assert!(came.is_ok(), "no zone sleeps for a monster");
    }
}

/// What the tree of a druid has in place of what its kind has.
struct Tree {
    dice: i8,
    sides: i8,
    attacks: i16,
    hit_bonus: i16,
    damage_bonus: i16,
    most_hit_points: i32,
}

impl Tree {
    /// Of a druid who is so good and would have so many hit points.
    fn of(level: i32, most_hit_points: i32) -> Tree {
        // A level is at most 127, so all of these fit.
        Tree {
            dice: (level / 20 + 1) as i8,
            sides: (level / 20 + 10) as i8,
            attacks: (level / 15).max(2) as i16,
            hit_bonus: (level / 15 + 25) as i16,
            damage_bonus: (level / 15 + 20) as i16,
            most_hit_points,
        }
    }
}

/// What a shape has by magic. Whatever is upon it, or was upon the own body, is not in these numbers.
fn better_of_both(
    game: &impl View,
    own: CharacterId,
    monster: CharacterId,
    tree: Option<Tree>,
    now: UnixTime,
) -> Option<Built> {
    let (is, it) = (
        game.world().character(own)?,
        game.world().character(monster)?,
    );
    let can_have = recovery::body(game, own, now)?;
    let has = is.life().hit_points();
    let mut numbers = *it.causes().own();
    let (mut attacks, mut hit_points) = (it.traits().attacks, it.life().hit_points());
    if let Some(tree) = tree {
        (numbers.dice, numbers.sides, attacks) = (tree.dice, tree.sides, tree.attacks);
        (numbers.hit_bonus, numbers.damage_bonus) = (tree.hit_bonus, tree.damage_bonus);
        numbers.most_hit_points = tree.most_hit_points;
        let part = i64::from(tree.most_hit_points) * i64::from(has);
        hit_points = (part / i64::from(can_have.most_hit_points())) as i32;
    }
    numbers.most_hit_points = numbers.most_hit_points.max(can_have.most_hit_points());
    numbers.more_mana = numbers.more_mana.max(can_have.most_mana());
    numbers.more_movement = numbers.more_movement.max(can_have.most_movement());
    let energy = it.energy();
    Some(Built {
        numbers,
        plays: it.plays(),
        race: it.traits().race,
        flags: it.traits().flags,
        attacks,
        hit_points: hit_points.max(has),
        energy: Energy::new(energy.mana().saturating_sub(30).max(70), energy.movement()),
    })
}

/// A god who is in this monster is themselves again, and reads it: `do_return` in purge_char. The monster is
/// about to go, and may be dying.
pub(crate) fn give_back(game: &mut impl Stage, monster: CharacterId) {
    let Some(words) = words(game.world(), monster) else {
        return;
    };
    if let Some(god) = game.world_mut().give_back(monster) {
        game.tell(god, words.own);
    }
}

/// Whoever acts in a body that is not their own goes back into that: `do_return`. A shape is gone
/// then, and nobody follows it, or it somebody, any more. Nothing happens in a monster that nobody
/// is in.
pub fn come_back(game: &mut (impl Saving + Sweeps), body: CharacterId) {
    let now = game.now();
    let words = words(game.world(), body);
    if goes_home(game, body, now, words) == Err(CannotChange::AtHome) {
        game.tell(body, "Arglebargle, glop-glyf!?!\n\r");
    }
}

/// Without any words nobody reads it, as when they take the next shape at once. Which one their own body is.
/// The dead come back in another way: `fight::death`.
fn goes_home(
    game: &mut (impl Saving + Sweeps),
    body: CharacterId,
    now: UnixTime,
    words: Option<Words>,
) -> Result<CharacterId, CannotChange> {
    let back = returns(game, body, now, words)?;
    if back.from.is_some() {
        save(game, back.body, false);
    }
    Ok(back.body)
}

/// They have been saved with all that is theirs in this body, and now leave in their own.
pub(crate) fn returns_after_save(
    game: &mut (impl Saving + Sweeps),
    body: CharacterId,
    kept: &Kept,
) -> Result<(), CannotChange> {
    let world = game.world();
    if world.name_of(world.who_is(body)) != Some(kept.account.name.as_bytes()) {
        return Err(CannotChange::NotTheirOwn);
    }
    let words = words(world, body);
    let now = game.now();
    returns(game, body, now, words).map(drop)
}

fn returns<G: Stage + Sweeps>(
    game: &mut G,
    body: CharacterId,
    now: UnixTime,
    words: Option<Words>,
) -> Result<Back, CannotChange> {
    let mut line = words.as_ref().map(|words| words.own);
    let mut tells = |game: &mut G, own| {
        if let Some(line) = line.take() {
            game.tell(own, line);
        }
    };
    if game.world().character(body).is_some_and(|is| is.is_shape()) {
        following::part(game, body);
        if game
            .world()
            .character(body)
            .is_some_and(|is| !is.life().is_dead())
        {
            zones::comes_from_storage(game, body, &mut tells);
        }
    }
    let mut returned = game.world_mut().steps_out(body, now)?;
    let own = returned.body;
    tells(game, own);
    if let Some(entered) = returned.entered.take() {
        game.arrived(entered);
    }
    let shape = returned.shape();
    if let Some(shape) = shape {
        if let Some(words) = &words {
            let act = Act::new(words.others, shape).towards(own).hidden();
            game.act(&act, To::Room);
        }
        fights_go_along(game, shape, own);
    }
    let back = game.world_mut().shape_ends(returned);
    if let Some(from) = &back.from {
        // trans_fights may leave fights for extract_char to stop.
        fight::too_few(game, from.left.ends.too_few);
    }
    Ok(back)
}

/// Somebody goes on fighting in another body, and whoever fights them fights that one, from the newest
/// in the game to the oldest: `trans_fights`.
fn fights_go_along(game: &mut impl Stage, from: CharacterId, to: CharacterId) {
    if let Some(whom) = game.world().opponent(from) {
        fight::stop(game, from);
        fight::begin(game, to, whom);
    } else if game.world().attacker_count(from) == 0 {
        // trans_fights returns early even when a crowd has left someone uncounted.
        return;
    }
    for who in game.world().attackers_by_age(from) {
        fight::stop(game, who);
        fight::begin(game, who, to);
    }
}
