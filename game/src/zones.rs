//! Zones: some rooms that get their monsters and items back from time to time.
//!
//! A zone grows older by an hour with each hour of the game. When it is older than its file says,
//! it is due at a random pulse of the next hour. Then it is [reset](reset), or if its file wants
//! that and somebody plays there, it waits another hour, and so on. A few zones can also be swept:
//! then the zone sleeps. A sweep leaves the Void alone. The next mortal visitor waits
//! for the reset to finish before entering. All zones that can be swept start asleep.
//!
//! [`Zones`] says what happens when, and does it step by step: [`Zones::advance`]. It asks for the
//! timers itself. Each [`Waiting`] goes off once. A manual reset can start the clock again
//! with a timer still pending, so a zone can have more than one timer.
//! It also keeps what has begun until it is over, so that nobody can leave a zone half reset.
//!
//! `spec/zones.spock` says what must hold of it, and `spec/waking.spock` who comes in when.

use crate::calendar::UnixTime;
use crate::newcomers::Parts;
use crate::random::Random;
use crate::sight::{View, is_immortal, is_player};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::{RoomNumber, ZoneNumber};
use crate::world::template::Zone;

mod clock;
pub mod limit;
pub mod reset;
pub mod sweep;

use clock::{Due, Rules, State};
use reset::{Reset, Start};
use sweep::Sweep;

/// The same decision as a sweep by hand, after looking at the connections.
#[cfg(kani)]
pub fn may_sweep(mode: i32, can_be_swept: bool, asleep: bool, empty: bool, has_void: bool) -> bool {
    let rules = Rules {
        mode,
        can_be_swept,
        lifespan: 1,
    };
    State::when_due(rules, asleep, empty, has_void) == Due::Sweep
}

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

/// Something has begun, or was already there. Take its [`Event`]s from [`Zones::advance`] until there
/// is none. Something else can begin in between, and is over before this one goes on.
///
/// Whoever throws it away stops nothing: what is left comes with the next timer of any zone. What it
/// stands for is in [`Zones`], and nobody else can have it:
///
/// ```compile_fail,E0603
/// fn stop_halfway(_: game::zones::reset::Reset) {}
/// ```
///
/// ```compile_fail,E0603
/// fn stop_halfway(_: game::zones::sweep::Sweep) {}
/// ```
#[derive(Debug)]
#[must_use = "the zone is reset by `advance`"]
pub struct Going {
    /// What lies below this in [`Zones::going`] began earlier.
    from: usize,
}

/// What the rest of the game has to do before the zones go on.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Event {
    Reset(reset::Event),
    Sweep(sweep::Event),
}

#[derive(Debug)]
enum Step {
    Reset(Reset),
    Sweep(Sweep),
}

/// A game whose zones are swept while nobody is there.
pub trait Sweeps: View {
    /// If this zone was swept, whatever belongs there comes back: [`Zones::visit`], and then
    /// [`Zones::advance`] until nothing more comes. The zone wakes when that is over.
    fn wake(&mut self, zone: ZoneNumber);
}

/// Somebody is about to come into a room, or to look into it from another one. If they are a mortal
/// player, its zone wakes before they see it: `fill_zone` of the server.
pub fn wake_for(game: &mut impl Sweeps, who: CharacterId, room: RoomId) {
    let world = game.world();
    let (Some(is), Some(ground)) = (world.character(who), world.room(room)) else {
        return;
    };
    let zone = ground.zone;
    if !world.stays_in_the_zone(who, room) && is_player(is) && !is_immortal(is, &world.rank(who)) {
        game.wake(zone);
    }
}

/// How old each zone is, and what is being done to some. There is one for a [`World`].
#[derive(Debug)]
pub struct Zones {
    states: Vec<State>,
    /// For each, until when the server remembers which unique items it has brought. It reads that
    /// nowhere, and what is left of it is a random number every few hours.
    cycles: Vec<UnixTime>,
    /// How many have had their first reset, or have none.
    started: usize,
    /// What has begun and is not over. The last one began while the one before it was going on, and
    /// goes first.
    going: Vec<Step>,
}

/// What a god sees of a zone: `show zones`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// In hours, if it grows older.
    pub age: Option<i32>,
    pub is_asleep: bool,
    pub cycle: UnixTime,
}

fn rules(zone: &Zone) -> Rules {
    Rules {
        lifespan: zone.lifespan,
        mode: zone.reset_mode,
        can_be_swept: zone.can_swap,
    }
}

/// Both a god and a timer have to find a zone ready to be swept.
fn when_due(world: &World, zone: ZoneNumber, empty: bool) -> Option<Due> {
    let rules = rules(world.zones().get(usize::from(zone.0))?);
    let has_void = world.find_room(RoomNumber::VOID).is_some();
    Some(State::when_due(
        rules,
        !world.is_open(zone),
        empty,
        has_void,
    ))
}

impl Zones {
    /// As the server begins. [`Zones::start`] is next.
    pub fn new(world: &World) -> Zones {
        let zones = world.zones();
        Zones {
            states: zones.iter().map(|zone| State::first(rules(zone))).collect(),
            cycles: vec![UnixTime(0); zones.len()],
            started: 0,
            going: Vec::new(),
        }
    }

    /// Every zone gets its first reset, one after the other. One that sleeps waits for a player.
    pub fn start(&mut self) -> Going {
        Going { from: 0 }
    }

    /// The next step of what is `going`, and what is to be done about it. None: it is over.
    #[expect(clippy::disallowed_methods, reason = "this is who says it")]
    pub fn advance(&mut self, going: &Going, parts: &mut Parts<'_, impl Random>) -> Option<Event> {
        loop {
            while self.going.len() > going.from {
                let event = match self.going.last_mut()? {
                    Step::Reset(reset) => reset.advance(parts).map(Event::Reset),
                    Step::Sweep(sweep) => sweep.advance(parts.world).map(Event::Sweep),
                };
                if event.is_some() {
                    return event;
                }
                match self.going.pop() {
                    Some(Step::Reset(reset)) => parts.world.wakes(reset.zone()),
                    Some(Step::Sweep(sweep)) => {
                        let zone = sweep.zone();
                        // If a mortal remains in a room that should have been cleared,
                        // give them the zone back immediately.
                        if parts.world.falls_asleep(zone).is_err() && self.reset_of(zone).is_none()
                        {
                            self.begin(zone, Start::Later, parts);
                        }
                    }
                    None => {}
                }
            }
            if going.from > 0 {
                return None;
            }
            let zone = self.next_to_start(parts.world)?;
            self.begin(zone, Start::First, parts);
        }
    }

    /// The next one that has had no reset yet and does not sleep.
    fn next_to_start(&mut self, world: &World) -> Option<ZoneNumber> {
        while self.started < self.states.len() {
            let zone = ZoneNumber(self.started as u16);
            self.started += 1;
            if !world.is_asleep(zone) {
                return Some(zone);
            }
        }
        None
    }

    /// An hour begins, with `Phase::Zones`: `zone_update`. Each zone that is too old now is due at
    /// some pulse of it.
    pub fn hour(&mut self, parts: &mut Parts<'_, impl Random>) {
        // The server draws a pulse of the hour, and not how long to wait.
        debug_assert!(parts.much_comes(), "not a new hour");
        for (which, state) in self.states.iter_mut().enumerate() {
            let (next, is_due) = state.after_an_hour(rules(&parts.world.zones()[which]));
            *state = next;
            if is_due {
                let waiting = Waiting(ZoneNumber(which as u16));
                let pulses = parts.random.number(0, 300);
                parts.world.waits(pulses, waiting);
            }
        }
    }

    /// Its timer has gone off: `zone_update_proc`. `empty` is whether nobody plays there: a player
    /// who has lost the connection does not count.
    ///
    /// No timer goes off while something else is going on. So what somebody has left halfway comes
    /// now, too.
    pub fn due(
        &mut self,
        waiting: Waiting,
        empty: bool,
        parts: &mut Parts<'_, impl Random>,
    ) -> Going {
        let zone = waiting.0;
        let world = &mut *parts.world;
        let Some(due) = when_due(world, zone, empty) else {
            return Going { from: 0 };
        };
        match due {
            Due::Reset => {
                self.begin(zone, Start::Later, parts);
            }
            Due::Sweep => self.begin_sweep(zone, world),
            // Somebody plays there. It is due again at the same pulse of the next hour.
            Due::Later => {
                world.waits(0, waiting);
            }
        }
        Going { from: 0 }
    }

    /// The timer stays, if there is one.
    pub fn sweep(&mut self, zone: ZoneNumber, empty: bool, world: &mut World) -> Option<Going> {
        if when_due(world, zone, empty)? != Due::Sweep {
            return None;
        }
        let from = self.going.len();
        self.begin_sweep(zone, world);
        Some(Going { from })
    }

    #[expect(clippy::disallowed_methods, reason = "this is who says it")]
    fn begin_sweep(&mut self, zone: ZoneNumber, world: &mut World) {
        self.states[usize::from(zone.0)] = State::Rests;
        world.closes(zone);
        self.going.push(Step::Sweep(Sweep::new(zone, world)));
    }

    /// A god wants it reset now. A timer it already has still goes off later, as in
    /// `god_resets` in `spec/zones.spock`.
    pub fn reset(&mut self, zone: ZoneNumber, parts: &mut Parts<'_, impl Random>) -> Going {
        let from = self.begin(zone, Start::Later, parts);
        Going { from }
    }

    /// Somebody wants to come into this zone, and cannot: [`CannotEnter::Asleep`]. It is awake when
    /// this is over. If somebody else has woken it already, this is the same reset. None: it is open.
    ///
    /// [`CannotEnter::Asleep`]: crate::world::live::CannotEnter::Asleep
    #[must_use]
    pub fn visit(&mut self, zone: ZoneNumber, parts: &mut Parts<'_, impl Random>) -> Option<Going> {
        if parts.world.is_open(zone) {
            return None;
        }
        let on_its_way = self.reset_of(zone).map(|from| Going { from });
        Some(on_its_way.unwrap_or_else(|| self.reset(zone, parts)))
    }

    /// The place in [`Zones::going`] of the reset that a zone waits for.
    fn reset_of(&self, zone: ZoneNumber) -> Option<usize> {
        let is_it = |step: &Step| matches!(step, Step::Reset(reset) if reset.zone() == zone);
        self.going.iter().position(is_it)
    }

    /// The place of the reset in [`Zones::going`]. It goes first, but not before a sweep of the same
    /// zone, which would take everything away again.
    fn begin(
        &mut self,
        zone: ZoneNumber,
        start: Start,
        parts: &mut Parts<'_, impl Random>,
    ) -> usize {
        const HOUR: i32 = 3600;
        let which = usize::from(zone.0);
        let now = parts.now();
        if now > self.cycles[which] {
            let more = parts.random.number(2 * HOUR, 8 * HOUR);
            self.cycles[which] = UnixTime(now.0 + i64::from(more));
        }
        self.states[which] = State::after_reset(rules(&parts.world.zones()[which]));
        let is_swept = |step: &Step| matches!(step, Step::Sweep(sweep) if sweep.zone() == zone);
        let sweep = self.going.iter().position(is_swept);
        let at = sweep.unwrap_or(self.going.len());
        self.going.insert(at, Step::Reset(Reset::new(zone, start)));
        at
    }

    pub fn show(&self, world: &World) -> impl Iterator<Item = (ZoneNumber, Shown)> {
        let all = self.states.iter().zip(&self.cycles).enumerate();
        all.map(|(which, (state, cycle))| {
            let zone = ZoneNumber(which as u16);
            let shown = Shown {
                age: match state {
                    State::Grows(age) => Some(*age),
                    State::Rests => None,
                },
                is_asleep: world.is_asleep(zone),
                cycle: *cycle,
            };
            (zone, shown)
        })
    }
}
