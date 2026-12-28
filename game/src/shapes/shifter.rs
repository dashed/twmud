//! What the skills of a shifter do that give them another body: `do_melt`, `do_cocoon` and `do_shift` in
//! skills.c. Whoever is in a shape already goes home first, and nobody reads that. In all of them they have
//! their own hit points, mana and age, and stay as strong as their mana lets them be.

use super::{Built, changes_into, goes_home, stands_by};
use crate::calendar::UnixTime;
use crate::effects::numbers::Numbers;
use crate::newcomers::{Making, Parts};
use crate::player::saving::Saving;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::MonsterFlags;
use crate::world::live::{CannotChange, Character, CharacterId, ItemId};
use crate::world::number::MonsterNumber;
use crate::zones::Sweeps;
use crate::{fight, following};

/// What a player reads if the world has no body of the kind that a skill gives them.
pub(crate) const NO_SUCH_BODY: &str = "This skill is experiencing technical difficulty.\n\r";

/// A body for which a shifter needs nothing but their own. They stay as strong and as clever in it as they
/// are, and only their charisma, their armor and their blows are those of its kind.
#[derive(Clone, Copy, Debug)]
pub struct Guise {
    pub kind: MonsterNumber,
    /// What they and the others read.
    pub reads: [&'static str; 2],
    /// It holds nothing: all that they have on them lies on the floor.
    pub drops_all: bool,
}

/// A player takes such a body, which was just made and is nowhere yet. Whoever cannot stays as they are.
pub(crate) fn becomes(
    game: &mut (impl Saving + Sweeps + Making),
    who: CharacterId,
    shape: CharacterId,
    guise: &Guise,
) -> Result<(), CannotChange> {
    let now = game.now();
    if game.world().opponent(who).is_some() {
        fight::stop(game, who);
    }
    let own = leaves_all(game, who, shape, now)?;
    // The pile's description comes before the store wakes, but the belongings stay with
    // their owner until the handover succeeds.
    let pile = if guise.drops_all {
        let Parts { world, random, .. } = game.parts();
        world.prepare_drop(own, random)
    } else {
        None
    };
    changes_into(game, own, shape, |game, store| {
        stands_by(game, shape, own);
        let taking = game.world_mut().steps_in(own, shape, store, now)?;
        let [reads, others] = guise.reads;
        game.tell(own, reads);
        game.act(&Act::new(others, own).hidden(), To::Room);
        if guise.drops_all {
            let Parts { world, random, .. } = game.parts();
            world.drops_all(shape);
            world.drops_coins(shape, pile, random);
        }
        let built = built(game, own, shape, now, |is, it, body| {
            let has = is.causes().own();
            let numbers = Numbers {
                strength: has.strength,
                dexterity: has.dexterity,
                intelligence: has.intelligence,
                wisdom: has.wisdom,
                constitution: has.constitution,
                ..body.numbers
            };
            let flags = it.traits().flags.with(MonsterFlags::SHIFTER);
            Built {
                numbers,
                race: is.traits().race,
                flags,
                plays: is.plays(),
                ..body
            }
        });
        Ok((taking.without_state(), built))
    })
}

/// A player becomes what this corpse was, or what this sample is of. Nothing is left of that. The shape was
/// just made and stands beside them. It has the race and all abilities of its kind. If it is one of those
/// that wear armor and wield weapons, it has none of what its kind has without them.
pub(crate) fn shifts_into(
    game: &mut (impl Saving + Sweeps),
    who: CharacterId,
    shape: CharacterId,
    remains: ItemId,
) -> Result<(), CannotChange> {
    // do_shift counts the new body as a shape before giving up the
    // old one. Either return can wake a zone, even on a failed change.
    let was = game.world_mut().begins_shift(shape);
    let result = take_sample(game, who, shape, remains);
    game.world_mut().ends_shift(was);
    result
}

fn take_sample(
    game: &mut (impl Saving + Sweeps),
    who: CharacterId,
    shape: CharacterId,
    remains: ItemId,
) -> Result<(), CannotChange> {
    let now = game.now();
    let own = leaves_all(game, who, shape, now)?;
    changes_into(game, own, shape, |game, store| {
        let act = |text| Act::new(text, own).with(remains).hidden();
        game.act(&act("You liquify and flow over $p, shifting!"), To::Actor);
        game.act(&act("$n shifts into $p!"), To::Room);
        game.world_mut().remove_item(remains);

        let taking = game.world_mut().steps_in(own, shape, store, now)?;
        let built = built(game, own, shape, now, |_, it, body| {
            let numbers = Numbers {
                saving_throws: [0; 5],
                ..body.numbers
            };
            let numbers = match it.is_humanoid() {
                true => Numbers {
                    armor: 100,
                    hit_bonus: 0,
                    damage_bonus: 0,
                    dice: 1,
                    sides: 2,
                    ..numbers
                },
                false => numbers,
            };
            let flags = MonsterFlags::ISNPC.with(MonsterFlags::SHIFTER);
            Built {
                numbers,
                flags,
                ..body
            }
        });
        game.world_mut().get_up(shape);
        Ok((taking, built))
    })
}

/// They are in their own body, and nobody follows them, nor they anybody. Which one that is.
fn leaves_all(
    game: &mut (impl Saving + Sweeps),
    who: CharacterId,
    shape: CharacterId,
    now: UnixTime,
) -> Result<CharacterId, CannotChange> {
    let own = match goes_home(game, who, now, None) {
        Err(CannotChange::AtHome) => who,
        other => other?,
    };
    game.world().can_go_into(own, shape)?;
    following::stop_all(game, own);
    Ok(own)
}

/// What a shape has of the own body that waits, whichever it is, and what `of` makes of both. Whatever is
/// upon them is with the shape by now, and not in these numbers.
fn built(
    game: &impl Stage,
    own: CharacterId,
    shape: CharacterId,
    now: UnixTime,
    of: impl FnOnce(&Character, &Character, Built) -> Built,
) -> Option<Built> {
    let world = game.world();
    let (is, it) = (world.character(own)?, world.character(shape)?);
    let has = is.causes().own();
    let numbers = Numbers {
        sex: has.sex,
        born: has.born,
        more_mana: has.more_mana,
        more_movement: has.more_movement,
        most_hit_points: world.most_hit_points(own, now),
        ..*it.causes().own()
    };
    let body = Built {
        numbers,
        plays: it.plays(),
        race: it.traits().race,
        flags: it.traits().flags,
        attacks: it.traits().attacks,
        hit_points: is.life().hit_points(),
        energy: *is.energy(),
    };
    Some(of(is, it, body))
}
