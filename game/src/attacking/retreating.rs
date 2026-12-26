//! `retreat`: whoever has learned it leaves a fight by the way that they name. `do_retreat` in skills.c.

use super::{
    Act, AffectFlags, CharacterId, Direction, Line, ROUND, Skill, Telling, To, fight, movement,
    whole,
};
use crate::commands::Call;
use crate::skills::{Cost, Draw, Drawn, Mana, Trial, UserScene, ask};

/// Whoever is let go also waits, but only from when they are there: [`leaves`].
const TRIAL: Trial = Trial {
    draw: Draw::Known,
    well: Cost {
        mana: Mana::Nothing,
        rounds: 0,
    },
    badly: Cost {
        mana: Mana::Nothing,
        rounds: 1,
    },
};

/// So long somebody waits who has looked for a way out, whether they went or not.
const TO_RETREAT: u32 = 3 * ROUND;

/// Somebody types `retreat`, and a direction. They lose no experience by it, as they would if they fled.
///
/// Who is let go and names no way that is open to them can try again at once, as in the server.
pub fn retreat(scene: &mut (impl UserScene + movement::Scene), call: Call) {
    let who = scene.myself();
    let Some(able) = ask(scene, call) else {
        return;
    };
    let world = scene.world();
    let (Some(is), Some(has)) = (world.character(who), world.flags_of(who)) else {
        return;
    };
    let is_webbed = is.causes().effects().any_of(Skill::Web as i16);
    let Some(whom) = world.opponent(who) else {
        let text = "Why would you need to retreat? You're not fighting.\n\r";
        return scene.tell(who, text);
    };
    if has.affected.has(AffectFlags::BERSERK) {
        let text = b"$CYRetreat like a coward?! $CRNever!\n\r";
        return scene.tell(who, Line::Colored(text));
    }
    if is_webbed || world.captor(who).is_some() {
        return scene.tell(who, "You can't retreat, you're all tied up!\n\r");
    }
    let way = Direction::typed(whole(able.argument()));
    if able.draw(scene, &TRIAL) == Drawn::Badly {
        let blocked = |text| Act::new(text, who).towards(whom);
        scene.act(&blocked("You $CRFAIL$CN to retreat."), To::Actor);
        scene.act(&blocked("You block $n's retreat."), To::Other);
        let text = "$n's retreat is blocked by $N!";
        return scene.act(&blocked(text).hidden(), To::Room);
    }
    let Some(way) = way else {
        return scene.tell(who, "Retreat yes, but which way?\n\r");
    };
    if movement::is_let_through(scene, who, way) {
        leaves(scene, who, way);
    }
}

/// They go this way, and whoever rides them leads. If they went, it is over for them and for whom they
/// fought.
fn leaves(scene: &mut (impl UserScene + movement::Scene), who: CharacterId, way: Direction) {
    let act = Act::new("$CyYou make a strategic retreat...", who);
    scene.act(&act, To::Actor);
    let act = Act::new("$Cy$n makes a strategic retreat...", who);
    scene.act(&act.hidden(), To::Room);
    let Some(from) = scene.world().room_of(who) else {
        return;
    };
    let feet = scene.world().rider(who).unwrap_or(who);
    if movement::step(scene, feet, way) {
        fight::leave(scene, who, from);
    }
    scene.waits(TO_RETREAT);
}
