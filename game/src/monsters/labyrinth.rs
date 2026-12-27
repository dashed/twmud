//! The two `temple_labrynth` procedures in spec_mobs.c.

use super::Procedure;
use crate::random::Random;
use crate::sight::can_see;
use crate::skills::Skill;
use crate::sounds::is_deaf;
use crate::spells::monster_casts_at;
use crate::spells::working::{Fate, Magic};
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Gone};
use rules::position::Position;

fn can_speak(scene: &impl Magic, who: CharacterId) -> bool {
    scene.world().is_awake(who) && !is_deaf(scene.world(), who)
}

pub(super) fn liar(scene: &mut impl Magic, who: CharacterId) -> Result<Procedure, Gone> {
    if !can_speak(scene, who) {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    }
    let advice = match scene.random().number(0, 15) {
        0 => "I'd go west if I were you.",
        1 => "I heard that Vile is a cute babe.",
        2 => "Going east will avoid the beast!",
        4 => "North is the way to go.",
        6 => "Dont dilly dally go south.",
        8 => "Great treasure lies ahead",
        10 => "I wouldn't kill the sentry if I were more than level 9. No way!",
        12 => "I am a very clever liar.",
        14 => {
            scene.says(who, "Loki is a really great guy!");
            let _ = scene.world().still_there(who)?;
            "Well.... maybe not..."
        }
        _ => "Then again I could be wrong!",
    };
    scene.says(who, advice);
    scene.world().still_there(who).map(Procedure::Everything)
}

/// In a fight the sentry addresses each visitor in room order, even
/// itself. The first it sees above level ten gets all its attention.
pub(super) fn sentry(scene: &mut impl Magic, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let position = world.character(who).ok_or(Gone)?.life().position();
    let Some(room) = world.room_of(who).filter(|_| {
        can_speak(scene, who)
            && position.known() == Some(Position::Fighting)
            && world.opponent(who).is_some()
    }) else {
        return world.still_there(who).map(Procedure::GoesOn);
    };
    let people: Vec<_> = world.people(room).collect();
    for other in people {
        // Speech can run programs. Someone who has gone is no longer
        // among the people the sentry can address.
        if scene.world().room_of(who) != Some(room) {
            break;
        }
        if scene.world().room_of(other) != Some(room) {
            continue;
        }
        if scene.world().level_of(other) > 10 && can_see(scene, who, other) {
            let text = "The sentry snaps out of his trance and ...";
            scene.act(&Act::new(text, who).hidden(), To::Room);
            scene.says(who, "You will die for your insolence, pig-dog!");
            // It asks again after every fireball, including when a
            // shield answered the last one.
            for _ in 0..4 {
                let _ = scene.world().still_there(who)?;
                let up = scene
                    .world()
                    .character(other)
                    .is_some_and(|is| is.life().position().is_above(Position::Sitting));
                if !up {
                    break;
                }
                let _: Fate = monster_casts_at(scene, who, Skill::Fireball, other, 15);
            }
            return scene.world().still_there(who).map(Procedure::Everything);
        }
        let text = "The sentry looks concerned and continues to push you away";
        scene.act(&Act::new(text, who).hidden(), To::Room);
        scene.says(who, "Leave me alone. My vows do not permit me to kill you!");
    }
    scene.world().still_there(who).map(Procedure::GoesOn)
}
