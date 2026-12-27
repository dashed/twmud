//! NudgeNudge in spec_mobs.c. Whether he is ready to leave
//! survives the loss of the leader, just like the patter.

use crate::following::{self, Manner};
use crate::random::Random;
use crate::sounds::is_deaf;
use crate::spells::working::Magic;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, Gone, Nudge};

use super::{Procedure, prey::Prey};
use Nudge::*;

#[derive(Clone, Copy)]
enum Part {
    Say(&'static str),
    NudgeOnce,
    WinkTwice,
}
use Part::*;

/// The last two choices only arrange to say goodbye next time.
fn plan(
    now: Option<Nudge>,
    draw: impl FnOnce(i32, i32) -> i32,
) -> (Option<Nudge>, &'static [Part]) {
    match now {
        None => (Some(Following), &[Say("Good Evenin' Squire!"), NudgeOnce]),
        Some(Leaving) => (None, &[Say("Evening, Squire")]),
        Some(Following) => {
            let parts: &'static [Part] = match draw(0, 20) {
                0 => &[
                    Say("Is your wife a goer?  Know what I mean, eh?"),
                    NudgeOnce,
                ],
                1 => &[
                    WinkTwice,
                    NudgeOnce,
                    NudgeOnce,
                    Say("Say no more!  Say no MORE!"),
                ],
                2 => &[
                    Say("You been around, eh?"),
                    Say("...I mean you've ..... done it, eh?"),
                    NudgeOnce,
                    NudgeOnce,
                ],
                3 => &[
                    Say("A nod's as good as a wink to a blind bat, eh?"),
                    NudgeOnce,
                    NudgeOnce,
                ],
                4 => &[Say("You're WICKED, eh!  WICKED!"), WinkTwice],
                5 => &[Say("Wink. Wink.")],
                6 => &[Say("Nudge. Nudge.")],
                7 | 8 => return (Some(Leaving), &[]),
                _ => &[],
            };
            (now, parts)
        }
    }
}

/// Both winks to himself come before either to the room. When
/// no leader remains, $N is left as written by the ordinary act.
fn gesture(
    scene: &mut impl Stage,
    who: CharacterId,
    own: &'static str,
    others: &'static str,
    times: u8,
) {
    for _ in 0..times {
        scene.act(&Act::new(own, who), To::Actor);
    }
    for _ in 0..times {
        let mut act = Act::new(others, who);
        if let Some(leader) = scene.world().leader(who) {
            act = act.towards(leader);
        }
        scene.act(&act, To::Room);
    }
}

pub(super) fn turn(scene: &mut impl Magic, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    if !world.is_awake(who) || world.opponent(who).is_some() {
        return world.still_there(who).map(Procedure::GoesOn);
    }
    let now = world.nudging(who);
    if now.is_none() {
        // This is the ordinary target search. Even this man needs
        // the aggressive flag to take an interest in anybody.
        let Some(whom) = Prey::Players.find(scene, who) else {
            return world.still_there(who).map(Procedure::GoesOn);
        };
        if following::begin(scene, who, whom, Manner::Openly).is_err() {
            return scene.world().still_there(who).map(Procedure::GoesOn);
        }
    }
    let (next, parts) = plan(now, |lo, hi| scene.random().number(lo, hi));
    if next.is_some() && next != now {
        scene.world_mut().nudges(who, next);
    }
    for &part in parts {
        match part {
            Say(words) => {
                if !is_deaf(scene.world(), who) {
                    scene.says(who, words);
                    scene.world().still_there(who)?;
                }
            }
            NudgeOnce => gesture(scene, who, "$n nudges you.", "$n nudges $N.", 1),
            WinkTwice => gesture(scene, who, "$n winks at you.", "$n winks at $N.", 2),
        }
    }
    if next.is_none() {
        following::stop(scene, who);
        scene.world_mut().nudges(who, None);
    }
    scene.world().still_there(who).map(Procedure::Everything)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn only_a_follower_draws_and_the_farewell_waits() {
        let roll: i32 = kani::any();
        kani::assume((0..=20).contains(&roll));
        let state: u8 = kani::any();
        kani::assume(state <= 2);
        let work = match state {
            0 => None,
            1 => Some(Following),
            _ => Some(Leaving),
        };
        let mut drew = false;
        let (next, parts) = plan(work, |low, high| {
            drew = true;
            assert!(low == 0 && high == 20);
            roll
        });
        assert!(drew == (state == 1));
        assert!(next.is_none() == (state == 2));
        if state == 0 {
            assert!(next == Some(Following) && parts.len() == 2);
        } else if state == 1 {
            assert!((next == Some(Leaving)) == (roll == 7 || roll == 8));
            assert!(parts.is_empty() == (roll > 6));
            if next == Some(Leaving) {
                let mut extra = false;
                let (done, last) = plan(next, |_, _| {
                    extra = true;
                    0
                });
                assert!(!extra && done.is_none() && last.len() == 1);
            }
        } else {
            assert!(parts.len() == 1);
        }
        kani::cover!(state == 0, "a greeting");
        kani::cover!(
            drew && roll == 1 && parts.len() == 4,
            "two winks and two nudges"
        );
        kani::cover!(
            drew && roll == 7 && next == Some(Leaving),
            "goodbye next time"
        );
        kani::cover!(
            drew && roll == 20 && next == Some(Following),
            "a silent turn"
        );
        kani::cover!(state == 2 && next.is_none(), "the farewell");
    }
}
