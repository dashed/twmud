//! Zones: some rooms that get their monsters and items back from time to time.
//!
//! A zone grows older by an hour with each hour of the game. When it is older than its file says,
//! it is due at a random pulse of the next hour. Then it is [reset](reset), or if its file wants
//! that and somebody plays there, it waits another hour, and so on. A few zones can also be swept:
//! then nobody and nothing is there until a player comes, and the zone is reset just before they
//! do. All of these start like that.
//!
//! [`Zones`] says what happens when, and gives a [`Reset`] or a [`Sweep`], which does it step by
//! step. It asks for the timers itself, and only it can make a [`Waiting`], so none is forgotten
//! and no zone comes twice.
//!
//! `spec/zones.spock` says what must hold of it.

use crate::calendar::UnixTime;
use crate::pulse::Heart;
use crate::random::Random;
use crate::world::live::World;
use crate::world::number::ZoneNumber;
use crate::world::template::Zone;

mod clock;
pub mod limit;
pub mod reset;
pub mod sweep;

use clock::{Due, Rules, State};
use reset::{Reset, Start};
use sweep::Sweep;

/// The timer of a zone that is due. Nobody else can make one:
///
/// ```compile_fail,E0423
/// use game::{world::number::ZoneNumber, zones::Waiting};
/// let mine = Waiting(ZoneNumber(1));
/// ```
///
/// and it is spent when the zone gets its turn, so a zone cannot have two for one timer:
///
/// ```compile_fail,E0382
/// use game::zones::Waiting;
/// fn twice(waiting: Waiting) -> [Waiting; 2] {
///     [waiting, waiting]
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Waiting(ZoneNumber);

impl Waiting {
    pub fn zone(&self) -> ZoneNumber {
        self.0
    }
}

/// What becomes of a zone that was due.
#[derive(Debug)]
#[must_use]
pub enum Turn {
    Reset(Reset),
    Sweep(Sweep),
    /// Somebody plays there. It is due again in an hour.
    Later,
}

/// How old each zone is. There is one for a [`World`].
#[derive(Clone, Debug)]
pub struct Zones {
    states: Vec<State>,
    /// For each, until when the server remembers which unique items it has brought. It reads that
    /// nowhere, and what is left of it is a random number every few hours.
    cycles: Vec<UnixTime>,
    /// How many have had their first reset, or have none.
    started: usize,
}

/// What a god sees of a zone: `show zones`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// In hours, if it grows older.
    pub age: Option<i32>,
    pub is_swept: bool,
    pub cycle: UnixTime,
}

fn rules(zone: &Zone) -> Rules {
    Rules {
        lifespan: zone.lifespan,
        mode: zone.reset_mode,
        can_be_swept: zone.can_swap,
    }
}

impl Zones {
    /// As the server starts. [`Zones::start`] is next.
    pub fn new(world: &World) -> Zones {
        let zones = world.zones();
        Zones {
            states: zones.iter().map(|zone| State::first(rules(zone))).collect(),
            cycles: vec![UnixTime(0); zones.len()],
            started: 0,
        }
    }

    /// The next of the resets with which a server starts, until there is none. A zone that is swept
    /// waits for a player.
    pub fn start<T>(
        &mut self,
        world: &World,
        heart: &Heart<T>,
        random: &mut impl Random,
    ) -> Option<Reset> {
        loop {
            let which = self.started;
            let state = *self.states.get(which)?;
            self.started += 1;
            if state != State::Swept {
                let zone = ZoneNumber(which as u16);
                return Some(self.begin(zone, Start::First, world, heart, random));
            }
        }
    }

    /// An hour begins, with `Phase::Zones`: `zone_update`. Each zone that is too old now is due at
    /// some pulse of it.
    pub fn hour<T: From<Waiting>>(
        &mut self,
        world: &World,
        heart: &mut Heart<T>,
        random: &mut impl Random,
    ) {
        // The server draws a pulse of the hour, and not how long to wait.
        debug_assert_eq!(heart.tick().of_the_hour().number(), 0, "not a new hour");
        for (which, (state, zone)) in self.states.iter_mut().zip(world.zones()).enumerate() {
            let (next, is_due) = state.after_an_hour(rules(zone));
            *state = next;
            if is_due {
                let waiting = Waiting(ZoneNumber(which as u16));
                heart.in_pulses(random.number(0, 300), waiting.into());
            }
        }
    }

    /// Its timer has gone off: `zone_update_proc`. `empty` is whether nobody plays there: a player
    /// who has lost the connection does not count.
    pub fn due<T: From<Waiting>>(
        &mut self,
        waiting: Waiting,
        empty: bool,
        world: &World,
        heart: &mut Heart<T>,
        random: &mut impl Random,
    ) -> Turn {
        let zone = waiting.0;
        let which = usize::from(zone.0);
        match self.states[which].when_due(rules(&world.zones()[which]), empty) {
            Due::Reset => Turn::Reset(self.reset(zone, world, heart, random)),
            Due::Sweep => {
                self.states[which] = State::Swept;
                Turn::Sweep(Sweep::new(zone, world))
            }
            Due::Later => {
                // The same pulse of the next hour.
                heart.in_pulses(0, waiting.into());
                Turn::Later
            }
        }
    }

    /// Resets a zone that is not due, because a god wants it.
    pub fn reset<T>(
        &mut self,
        zone: ZoneNumber,
        world: &World,
        heart: &Heart<T>,
        random: &mut impl Random,
    ) -> Reset {
        self.begin(zone, Start::Later, world, heart, random)
    }

    /// A mortal player is about to get into a room of this zone. If it was swept, it has to be reset
    /// before they are there.
    #[must_use]
    pub fn visit<T>(
        &mut self,
        zone: ZoneNumber,
        world: &World,
        heart: &Heart<T>,
        random: &mut impl Random,
    ) -> Option<Reset> {
        let is_swept = self.states.get(usize::from(zone.0)) == Some(&State::Swept);
        is_swept.then(|| self.reset(zone, world, heart, random))
    }

    fn begin<T>(
        &mut self,
        zone: ZoneNumber,
        start: Start,
        world: &World,
        heart: &Heart<T>,
        random: &mut impl Random,
    ) -> Reset {
        const HOUR: i32 = 3600;
        let which = usize::from(zone.0);
        let now = heart.now();
        if now > self.cycles[which] {
            let more = random.number(2 * HOUR, 8 * HOUR);
            self.cycles[which] = UnixTime(now.0 + i64::from(more));
        }
        self.states[which] = State::after_reset(rules(&world.zones()[which]));
        Reset::new(zone, start)
    }

    pub fn show(&self) -> impl Iterator<Item = (ZoneNumber, Shown)> {
        let all = self.states.iter().zip(&self.cycles).enumerate();
        all.map(|(which, (state, cycle))| {
            let shown = Shown {
                age: match state {
                    State::Grows(age) => Some(*age),
                    State::Rests | State::Swept => None,
                },
                is_swept: *state == State::Swept,
                cycle: *cycle,
            };
            (ZoneNumber(which as u16), shown)
        })
    }
}
