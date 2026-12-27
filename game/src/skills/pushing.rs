//! One person tries to push another through an exit. Only a rebound costs time:
//! do_push and push_message in skills.c.

use super::feats::TWO_ROUNDS_ON_FAILURE;
use super::{Able, Drawn, Played};
use crate::fight;
use crate::movement::heading;
use crate::random::Random;
use crate::spells::working::turns_on;
use crate::telling::{Act, Line, Phrase, Telling, To};
use crate::world::flags::RoomFlags;
use crate::world::live::CharacterId;
use crate::world::number::Direction;
use rules::position::Position;

const MOVES: i32 = 10;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Annoyed,
    Bounces,
    Attacks,
    Pushed,
}

/// The two chances a monster has to fight back, with the contest of strength between them.
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Push {
    player: bool,
    higher: bool,
    known: u8,
    strength: u8,
    percent: u8,
    weight: i32,
    theirs: i32,
}

impl Push {
    fn attempt(&self, mut roll: impl FnMut(i32) -> i32) -> Outcome {
        if !self.player && (self.higher || roll(101) > i32::from(self.known)) {
            return Outcome::Annoyed;
        }
        let strength = i32::from(self.strength) + i32::from(self.percent) / 25;
        if roll(30) >= 15 + strength.max(self.weight / 30) - self.theirs / 30 {
            return Outcome::Bounces;
        }
        // Even for a player the server takes this last draw.
        if roll(9) < 4 && !self.player {
            Outcome::Attacks
        } else {
            Outcome::Pushed
        }
    }
}

pub(super) fn push(stage: &mut impl Played, mut able: Able<'_>) {
    let me = stage.player();
    let rest = able.take_rest();
    let Some(whom) = able.target(stage, able.skill()) else {
        return;
    };
    let world = stage.world();
    let (Some(room), Some(one), Some(other)) = (
        world.room_of(me),
        world.character(me),
        world.character(whom),
    ) else {
        return;
    };
    if world.opponent(me).is_some() {
        return stage.tell(me, "You're too busy fighting to try and push someone!\n\r");
    }
    if world.attackers(whom).next().is_some() {
        return stage.tell(me, "You can't get close enough to them to push!\n\r");
    }
    if world.mount(me).is_some() {
        return stage.tell(me, "You can't push someone while you are mounted.\n\r");
    }
    if i32::from(one.energy().movement()) < MOVES {
        return stage.act(
            &Act::new("You don't have enough mobility to push.", me).hidden(),
            To::Actor,
        );
    }
    if world
        .room(room)
        .is_some_and(|room| room.flags.has(RoomFlags::NO_PUSH))
    {
        return stage.tell(
            me,
            Line::Colored(b"$CBSome mystical force prevents you from pushing here.$CN\n\r"),
        );
    }
    if other.life().position().known() != Some(Position::Standing) {
        return stage.tell(me, "That person is not in any position to be pushed.\n\r");
    }
    if world.rider(whom).is_some() {
        return stage.tell(me, "That creature is being ridden, and is unpushable.\n\r");
    }
    if rest.is_empty() {
        return stage.tell(me, "Which direction do you wish to push them in?\n\r");
    }
    let Some(way) = Direction::typed(rest) else {
        return stage.tell(me, "Push which way?\n\r");
    };
    if fight::is_open(world, room, way).is_none() {
        return stage.tell(me, "There's no exit in that direction.\n\r");
    }
    let (Some(us), Some(them)) = (world.contender(me), world.contender(whom)) else {
        return;
    };
    let push = Push {
        player: other.is_player(),
        higher: them.level > us.level,
        known: world.skill_of(me, able.skill()).unwrap_or_default(),
        strength: us.abilities.strength(),
        percent: us.abilities.strength_percent(),
        weight: us.weight,
        theirs: them.weight,
    };
    stage.world_mut().pay_movement(me, MOVES);
    let outcome = push.attempt(|most| stage.random().number(1, most));
    let _ = able.draw_first(stage, &TWO_ROUNDS_ON_FAILURE, |stage| {
        match outcome {
            Outcome::Annoyed => {
                stage.tell(
                    me,
                    Line::Colored(b"$CrYou try to push, but just manage to annoy your victim!\n\r"),
                );
                for (to, text) in [
                    (
                        To::Other,
                        "You become very angry as $n tries to push you around!",
                    ),
                    (
                        To::Room,
                        "$Cr$n tries to push $N but only manages to anger $M!",
                    ),
                ] {
                    stage.act(&Act::new(text, me).towards(whom).hidden(), to);
                }
                turns_on(stage, whom, me);
            }
            Outcome::Attacks => {
                stage.act(
                    &Act::new("$n is tired of being pushed around and attacks!", whom).hidden(),
                    To::Room,
                );
                stage.tell(whom, "You're tired of being pushed around and attack!\n\r");
                turns_on(stage, whom, me);
            }
            Outcome::Bounces => {
                message(stage, me, whom, None);
                return Some(Drawn::Badly);
            }
            Outcome::Pushed => message(stage, me, whom, Some(way)),
        }
        Some(Drawn::Well)
    });
    if outcome == Outcome::Pushed {
        // Everybody has read of it already, even if the step itself fails.
        stage.pushed(whom, way);
    }
}

fn message(stage: &mut impl Played, me: CharacterId, whom: CharacterId, way: Option<Direction>) {
    let lines = if way.is_some() {
        [
            "$n throws $mself against you, pushing you ",
            "You throw yourself against $N and push $M ",
            "$Cb$n throws $mself against $N and pushes $M out of the room ",
        ]
    } else {
        [
            "$n throws $mself against you, but fails to accomplish anything.",
            "You throw yourself against $N and fail to push $M anywhere.",
            "$n throws $mself against $N and bounces off.",
        ]
    };
    for (to, text) in [To::Other, To::Actor, To::Room].into_iter().zip(lines) {
        let mut line = Phrase::from(text);
        if let Some(way) = way {
            line = line.then(heading(way)).then("!");
        }
        stage.act(&Act::new(line, me).towards(whom), to);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// All four endings and the order of the draws. Weight and strength include
    /// the cases where the stronger person fails, and equality at the boundary.
    #[kani::proof]
    fn only_a_monster_can_take_offence() {
        let push: Push = kani::any();
        let learned: i32 = kani::any();
        let strength: i32 = kani::any();
        let temper: i32 = kani::any();
        kani::assume((1..=101).contains(&learned));
        kani::assume((1..=30).contains(&strength));
        kani::assume((1..=9).contains(&temper));
        let mut draws = [0; 3];
        let mut count = 0;
        let result = push.attempt(|most| {
            draws[count] = most;
            count += 1;
            match most {
                101 => learned,
                30 => strength,
                9 => temper,
                _ => unreachable!(),
            }
        });

        let trained = learned <= i32::from(push.known);
        let tries = push.player || (!push.higher && trained);
        let force = i32::from(push.strength) + i32::from(push.percent) / 25;
        let need = strength + push.theirs / 30 - 15;
        let wins = need < force || need < push.weight / 30;
        let (ending, expected) = if !tries {
            (
                Outcome::Annoyed,
                if push.higher { [0, 0, 0] } else { [101, 0, 0] },
            )
        } else if !wins {
            (
                Outcome::Bounces,
                if push.player {
                    [30, 0, 0]
                } else {
                    [101, 30, 0]
                },
            )
        } else if push.player {
            (Outcome::Pushed, [30, 9, 0])
        } else if temper <= 3 {
            (Outcome::Attacks, [101, 30, 9])
        } else {
            (Outcome::Pushed, [101, 30, 9])
        };
        assert!(result == ending);
        assert!(draws == expected);
        kani::cover!(result == Outcome::Annoyed && push.higher);
        kani::cover!(result == Outcome::Annoyed && !push.higher);
        kani::cover!(result == Outcome::Bounces && need == force && need > push.weight / 30);
        kani::cover!(result == Outcome::Attacks && learned == i32::from(push.known));
        kani::cover!(result == Outcome::Pushed && push.player && temper <= 3);
        kani::cover!(result == Outcome::Pushed && !push.player && need >= force);
    }
}
