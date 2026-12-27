//! The trapper lies on the floor. Anything mortal standing on it
//! can be caught, even another monster it cannot see.

use crate::fight::{Means, Strike, WithoutKiller};
use crate::random::Random;
use crate::scraps;
use crate::sight::is_immortal;
use crate::spells::saving::Saving;
use crate::spells::working::{Magic, saves};
use crate::telling::{Act, Telling, To};
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, Gone};

use super::Procedure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip<T> {
    Gets(T),
    Holds(T),
}

/// Flight protects until caught. An immortal is safe in either case.
fn grip<T: Copy + Eq>(
    who: T,
    fighting: Option<T>,
    mut around: impl Iterator<Item = T>,
    safe: impl Fn(T) -> bool,
    mut flies: impl FnMut(T) -> bool,
) -> Option<Grip<T>> {
    if let Some(other) = fighting {
        return (!safe(other)).then_some(Grip::Holds(other));
    }
    around
        .find(|&other| other != who && !safe(other) && !flies(other))
        .map(Grip::Gets)
}

pub(super) fn turn(
    scene: &mut (impl Magic + WithoutKiller),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if !world.is_awake(who) {
        return Ok(Procedure::GoesOn(here));
    }
    let safe = |id| {
        world
            .character(id)
            .is_none_or(|is| is_immortal(is, &world.rank(id)))
    };
    let flies = |id| {
        world
            .flags_of(id)
            .is_some_and(|flags| flags.affected.has(AffectFlags::FLYING))
    };
    let people = world.people(world.room_of(who).ok_or(Gone)?);
    let victim = match grip(who, world.opponent(who), people, safe, flies) {
        None => return Ok(Procedure::GoesOn(here)),
        Some(Grip::Gets(whom)) => {
            crate::spells::working::turns_on(scene, who, whom);
            return scene.world().still_there(who).map(Procedure::Everything);
        }
        Some(Grip::Holds(whom)) => whom,
    };

    // Wear and tear only. No hit points, even when it kills.
    let amount = scene.random().number(0, 7);
    scraps::falls_on(scene, victim, Means::Strike(Strike::Crush), amount);
    let line = |words| Act::new(words, victim).towards(who);
    if saves(scene, victim, Saving::Paralysis, 0) {
        scene.act(
            &line("You can hardly breathe, $N is suffocating you!"),
            To::Actor,
        );
        scene.act(
            &line("$N is stifling $n, who will suffocate soon!"),
            To::Room,
        );
    } else {
        scene.act(&line("You gasp for air inside $N!"), To::Actor);
        scene.act(&line("$N stifles you. You asphyxiate and die!"), To::Actor);
        scene.act(&line("$n has suffocated inside $N!"), To::Room);
        scene.act(&line("$n is dead!"), To::Room);
        if let Some(death) = scene.world_mut().kill(victim) {
            scene.dies(death.unrewarded());
        }
    }
    scene.world().still_there(who).map(Procedure::Everything)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(5)]
    fn flight_only_helps_before_the_first_grip() {
        let fighting: bool = kani::any();
        let immortal: bool = kani::any();
        let flying: bool = kani::any();
        let second_safe: bool = kani::any();
        let second_flies: bool = kani::any();
        let mut looked = false;
        let people = [0, 1, 2].into_iter().inspect(|_| looked = true);
        let mut checked_flight = false;
        let safe = |n| match n {
            1 => immortal,
            2 => second_safe,
            _ => false,
        };
        let flies = |n| match n {
            1 => flying,
            2 => second_flies,
            _ => false,
        };
        let picked = grip(0, fighting.then_some(1), people, safe, |n| {
            checked_flight = true;
            flies(n)
        });
        assert!(looked != fighting);
        if fighting {
            assert!(!checked_flight);
            assert!(picked == if immortal { None } else { Some(Grip::Holds(1)) });
        } else if !immortal && !flying {
            assert!(picked == Some(Grip::Gets(1)));
        } else if !second_safe && !second_flies {
            assert!(picked == Some(Grip::Gets(2)));
        } else {
            assert!(picked.is_none());
        }
        kani::cover!(fighting && flying && picked.is_some(), "too late to fly");
        kani::cover!(
            fighting && immortal && picked.is_none(),
            "an immortal escapes"
        );
        kani::cover!(
            flying && picked == Some(Grip::Gets(2)),
            "first to touch the floor"
        );
        kani::cover!(
            !fighting && flying && second_flies && picked.is_none(),
            "nobody on the floor"
        );
    }
}
