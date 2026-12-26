//! What the skills of a shifter do that give them another body: `do_melt`, `do_cocoon` and `do_shift` in
//! skills.c. Whoever is in a shape already goes home first, and nobody reads that. In all of them they have
//! their own hit points, mana and age, and stay as strong as their mana lets them be.

use super::{Built, begins, goes_home, stands_by, store_for};
use crate::calendar::UnixTime;
use crate::effects::numbers::Numbers;
use crate::newcomers::{Making, Parts};
use crate::player::saving::Saving;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::MonsterFlags;
use crate::world::live::money::{Coins, Purse};
use crate::world::live::{CannotChange, Character, CharacterId, ItemId, Place};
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
    let store = store_for(game, own)?;
    stands_by(game, shape, own);
    let taking = game.world_mut().steps_in(own, shape, store, now)?;
    let [reads, others] = guise.reads;
    game.tell(own, reads);
    game.act(&Act::new(others, own).hidden(), To::Room);
    if guise.drops_all {
        drops_all(game, shape);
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
    begins(game, shape, taking, built);
    Ok(())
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
    let now = game.now();
    let own = leaves_all(game, who, shape, now)?;
    let store = store_for(game, own)?;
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
    begins(game, shape, taking, built);
    Ok(())
}

/// They are in their own body, and nobody follows them, nor they anybody. Which one that is.
fn leaves_all(
    game: &mut impl Saving,
    who: CharacterId,
    shape: CharacterId,
    now: UnixTime,
) -> Result<CharacterId, CannotChange> {
    let own = match goes_home(game, who, now, None) {
        Err(CannotChange::AtHome) => who,
        other => other?,
    };
    game.world().can_go_into(own, shape)?;
    following::part(game, own);
    Ok(own)
}

/// All that somebody has lies on the floor, and their coins in a pile.
fn drops_all(game: &mut impl Making, who: CharacterId) {
    let Parts { world, random, .. } = game.parts();
    world.drops_all(who);
    let floor = world.room_of(who).map(Place::Room);
    let has = world.money(who).and_then(|has| Coins::new(has.in_hand()));
    if let Some((floor, coins)) = floor.zip(has) {
        let pile = world.new_pile(Purse::Hand(who), coins, floor, random);
        debug_assert!(pile.is_ok(), "they have as many, and the room is there");
    }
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
