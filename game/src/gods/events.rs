//! What the gods can read about the timers of a game. See `do_events` in events.c.
//! A number is the place in the whole queue at the time of the command.

use crate::commands::{begins, first_that_counts};
use crate::effects::lasting::{Effect, Lasts};
use crate::pulse::Heart;
use crate::pulse::timers::Due;
use crate::world::live::{Timer, World};

#[derive(Clone, Copy)]
enum Clock {
    Pulse,
    Real,
}

impl Clock {
    fn when(self, due: Due, present: bool) -> Option<i64> {
        match (self, due, present) {
            (Self::Pulse, Due::Pulse(at), true) => Some(i64::from(at.of_the_hour().number())),
            (Self::Real, Due::Time(at), true) => Some(at.0),
            _ => None,
        }
    }
}

/// `do_events` and `display_event` have 256 bytes for each word and line, including the end.
const ROOM: usize = 255;

pub fn events(heart: &mut Heart<Timer>, world: &mut World, argument: &[u8]) -> Vec<u8> {
    let (kind, behind) = first_that_counts(argument);
    let (mut mask, _) = first_that_counts(behind);
    mask.truncate(ROOM);
    let (clock, mut text) = if begins(&kind, "pulse") {
        let now = heart.tick().of_the_hour().number();
        (
            Clock::Pulse,
            format!("Pulse Events: ({now})\n\r").into_bytes(),
        )
    } else if begins(&kind, "real") {
        let now = heart.now().0;
        (
            Clock::Real,
            format!("Real Events: ({now})\n\r").into_bytes(),
        )
    } else {
        return b"events <pulse|real> [mask]\n\r".to_vec();
    };
    heart.hears(world);
    let mut list = Vec::new();
    for (timer, what) in heart.timers().waiting() {
        if let Some(when) = clock.when(timer.due(), what.is_there(world)) {
            list.push((when, what));
        }
    }
    // C++ visits the slots of the hour starting at zero. Keep the order among ties.
    list.sort_by_key(|&(when, _)| when);
    for (index, (when, what)) in list.into_iter().enumerate() {
        if let Some(tag) = tag(what, world)
            && tag.starts_with(&mask)
        {
            let start = text.len();
            let sign = if when < 0 { "-" } else { "" };
            let line = format!("#{} {sign}{:010} ", index + 1, when.unsigned_abs());
            text.extend_from_slice(line.as_bytes());
            text.extend_from_slice(&tag);
            text.extend_from_slice(b"\n\r");
            text.truncate(start + ROOM);
        }
    }
    text
}

fn tag(timer: &Timer, world: &World) -> Option<Vec<u8>> {
    Some(match timer {
        Timer::Room(room) => room.tag(world)?.into_bytes(),
        Timer::Zone(waiting) => waiting.zone().to_string().into_bytes(),
        Timer::Shutdown(_) => b"auto shutdown".to_vec(),
        Timer::Sound(sound) => sound.tag(),
        Timer::Decay(decay) => decay.tag().to_vec(),
        Timer::Rite(rite) => format!("spevent {}", rite.event_number(world)?).into_bytes(),
        Timer::Effect(lasting) => affect(lasting.on(world)?),
        Timer::Menu(timer) => affect(timer.label()?),
    })
}

/// A stun or charm read from a save is an ordinary effect, with its time in hours.
fn affect(effect: &Effect) -> Vec<u8> {
    match effect.lasts {
        Lasts::Rounds => b"stun".to_vec(),
        // Dispel ends payment without changing the name under which the timer was queued.
        Lasts::Mana { .. } if effect.charms() => b"charm".to_vec(),
        _ => {
            let change = effect.change;
            format!(
                "affect {} {} {} {}",
                effect.of, change.on, change.by, change.flags
            )
            .into_bytes()
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::calendar::UnixTime;
    use crate::pulse::{PULSES_IN_AN_HOUR, Tick};

    #[kani::proof]
    fn only_a_live_timer_on_its_clock_is_listed() {
        let pulse: u64 = kani::any();
        let second: i64 = kani::any();
        let live: bool = kani::any();
        let tick = Due::Pulse(Tick(pulse));
        let time = Due::Time(UnixTime(second));
        let slot = (pulse % u64::from(PULSES_IN_AN_HOUR)) as i64;
        kani::cover!(live && pulse > 300 && slot == 0);
        kani::cover!(live && second < 0);
        kani::cover!(!live);
        assert!(Clock::Pulse.when(tick, live) == live.then_some(slot));
        assert!(Clock::Real.when(time, live) == live.then_some(second));
        assert!(Clock::Pulse.when(time, live).is_none());
        assert!(Clock::Real.when(tick, live).is_none());
    }
}
