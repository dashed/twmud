//! Three waves of energy in the room where they began. The clock, caster and room are
//! the world's to keep together. See `do_pulse_skill` and `pulse_effect` in skills.c.

use super::feats::usual;
use super::user::Played;
use super::{Able, Draw, Drawn, Skill, Trial};
use crate::fight::{self, Means};
use crate::random::Random;
use crate::spells::harm::may_hurt;
use crate::spells::working::Magic;
use crate::telling::{Act, Line, Phrase, Telling, To};
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, Pulsing, RoomId, Wave};

/// The name and the rest of the line together: MAX_INPUT_LENGTH less the terminator.
const LINE: usize = 1023;

pub(super) fn pulse(stage: &mut impl Played, able: Able<'_>) {
    const TRIAL: Trial = Trial {
        draw: Draw::Nothing,
        ..usual(4)
    };
    let me = stage.player();
    let world = stage.world();
    let Some(room) = world.room_of(me) else {
        return;
    };
    // This second check always uses the flag, even when peace has been turned off.
    if world
        .room(room)
        .is_some_and(|here| here.flags.has(RoomFlags::PEACEFUL))
    {
        let why = b"$CWIt's way too peaceful here for such an action.$CN\n\r";
        return stage.tell(me, Line::Colored(why));
    }
    if !able.on_own(stage) {
        stage.tell(me, "You fail to create a pulse of energy.\n\r");
        let _ = able.draw_first(stage, &TRIAL, |_| Some(Drawn::Badly));
        return;
    }
    let _: Drawn = able.draw(stage, &TRIAL);
    stage.tell(me, "You let off a rather large pulse of energy\n\r");
    let mut name = fight::name_of(stage.world(), me);
    name.extend_from_slice(b" lets off a large pulse of energy!\n\r");
    name.truncate(LINE);
    stage.tell_room(room, &name, &[me]);
    stage.world_mut().sends_pulse(me);
}

pub(super) fn goes_on(stage: &mut impl Magic, pulse: Pulsing) {
    let Some((me, room, wave)) = pulse.active(stage.world()) else {
        return;
    };
    if let Some(zone) = stage.world().room(room).map(|here| here.zone) {
        wave.announces(stage, me, room);
        // All characters, newest first. A blow can remove anyone, even the caster or the room.
        let mut next = stage.world().characters().next().map(|(id, _)| id);
        while let Some(who) = next {
            let world = stage.world();
            if pulse.active(world).is_none() {
                break;
            }
            if let Some(here) = world.room_of(who) {
                if here == room {
                    if may_hurt(stage, me, who) {
                        wave.strikes(stage, me, room, who);
                    }
                } else if world.room(here).is_some_and(|there| there.zone == zone) {
                    stage.act(&Act::new(wave.distant(), who), To::Actor);
                }
            }
            next = stage.world().character_before(who);
        }
    }
    stage.world_mut().after_wave(pulse);
}

impl Wave {
    fn announces(self, stage: &mut impl Magic, me: CharacterId, room: RoomId) {
        match self {
            Self::First => {
                if stage.world().room_of(me) == Some(room) {
                    stage.tell(me, "Your energy pulse fills the room with radiance!\n\r");
                }
                stage.tell_room(room, "Energy pulses throughout the room!\n\r", &[me]);
            }
            Self::Shock => {
                let text = b"$CrAll of the energy in the room is sucked into the pulse!$CN\n\r";
                stage.tell_room(room, Line::Colored(text), &[]);
            }
            Self::Last => {
                stage.tell_room(room, "The room erupts into a ball of pure energy!\n\r", &[])
            }
        }
    }

    fn distant(self) -> &'static str {
        match self {
            Self::First => "You hear a deafening boom in the distance.",
            Self::Shock => "You hear a large whooshing sound in the distance.",
            Self::Last => "The floor jumps as an earth shattering boom rocks the area.",
        }
    }

    /// Only the first and last waves can miss. The shockwave uses no accuracy draw.
    pub(crate) fn sides(self, known: u8, roll: impl FnOnce() -> i32) -> Option<i32> {
        match self {
            Self::First => (roll() <= known.into()).then_some(10),
            Self::Shock => Some(5),
            Self::Last => (roll() <= known.into()).then_some(20),
        }
    }

    fn strikes(self, stage: &mut impl Magic, me: CharacterId, room: RoomId, who: CharacterId) {
        let level = stage.world().level_of(me);
        let known = stage.world().skill_of(me, Skill::Pulse).unwrap_or_default();
        let die = self.sides(known, || stage.random().number(1, 101));
        let damage = die.map_or(0, |sides| stage.random().dice(level.into(), sides));
        let [one, all] = self.words(die.is_some());
        if stage.world().room_of(me) == Some(room) {
            let act = |text: Phrase| Act::new(text, me).towards(who);
            stage.act(&act(one.into()), To::Other);
            stage.act(&act(all.into()).hidden(), To::Room);
            let own = fight::shown(stage.world(), me, all.into(), damage);
            stage.act(&act(own), To::Actor);
        } else {
            // From afar the name is literal, even for those who cannot see the victim.
            fight::stop(stage, me);
            let name = fight::name_of(stage.world(), who);
            let (before, after) = all.split_once("$N").unwrap_or((all, ""));
            let mut seen = [before.as_bytes(), &name, after.as_bytes(), b"\n\r"].concat();
            seen.truncate(LINE);
            stage.tell_room(room, Line::Colored(&seen), &[who]);
            let own = [one.as_bytes(), b"\n\r"].concat();
            stage.tell(who, Line::Colored(&own));
        }
        // Even a miss provokes the victim. Only the first wave calls AddHated.
        if self == Self::First
            && stage
                .world()
                .character(who)
                .is_some_and(|is| !is.is_player())
        {
            stage.hates(who, me);
        }
        let _ = stage.hurt(me, who, damage, Means::Skill(Skill::Pulse));
    }

    fn words(self, hits: bool) -> [&'static str; 2] {
        match (self, hits) {
            (Self::First, false) => [
                "You avoid the effect of the $CWenergy pulse$CN.",
                "The $CWenergy pulse$CN has no effect on $N!",
            ],
            (Self::First, true) => [
                "You are enveloped by the $CWenergy pulse$CN.",
                "The $CWenergy pulse$CN envelops $N!",
            ],
            (Self::Shock, _) => [
                "You are hit by the shockwave!",
                "$N is hit by the shockwave!",
            ],
            (Self::Last, false) => [
                "You barely escape the sudden release of energy!",
                "$N barely escape the sudden release of energy!",
            ],
            (Self::Last, true) => [
                "$CRYour flesh is ripped apart by the sudden release of energy!$CN",
                "$CR$N's flesh is ripped apart by the sudden release of energy!$CN",
            ],
        }
    }
}
