//! What has begun in the world and waits for its time, until the heart of the game has it: an effect, a
//! corpse that rots, a sound, a zone that is due.
//!
//! An effect begins in a spell, a skill, a program or a login, and none of them has to think of its timer:
//! [`World`] notes it here. All that begins is in one list, in the order in which it began, and
//! [`Heart::next`] takes it from there before anything else happens. That order matters: of two that are due
//! together, the one that began last comes first.

use std::num::NonZeroU32;

use super::{CharacterId, Moved, Performing, World};
use crate::decay::Decaying;
use crate::effects::EffectId;
use crate::effects::lasting::Effect;
use crate::gods::shutdown::Next;
use crate::pulse::{Event, Heart};
use crate::session::MenuTimer;
use crate::sounds::Sounding;
use crate::zones::Waiting;

/// What waits for its time.
#[derive(Debug, PartialEq, Eq)]
pub enum Timer {
    Zone(Waiting),
    Sound(Sounding),
    Decay(Decaying),
    Effect(Lasting),
    Menu(MenuTimer),
    Room(super::RoomTimer),
    Rite(Performing),
    /// A god has set a time for the end of the game.
    Shutdown(Next),
}

/// The timer of an effect. There is one for each: only the world makes one, when the effect begins, and
/// nobody can copy it.
///
/// ```compile_fail,E0451
/// use game::{effects::EffectId, world::live::{CharacterId, Lasting}};
/// fn another(who: CharacterId, effect: EffectId) -> Lasting {
///     Lasting { who, effect }
/// }
/// ```
/// ```compile_fail,E0382
/// use game::world::live::Lasting;
/// fn twice(one: Lasting) -> [Lasting; 2] {
///     [one, one]
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the effect would never end"]
pub struct Lasting {
    who: CharacterId,
    effect: EffectId,
}

impl Lasting {
    pub(crate) fn on<'a>(&self, world: &'a World) -> Option<&'a Effect> {
        world
            .character(self.who)?
            .causes()
            .effects()
            .get(self.effect)
    }

    /// Whom the effect is on.
    pub fn who(&self) -> CharacterId {
        self.who
    }

    pub fn effect(&self) -> EffectId {
        self.effect
    }
}

impl Timer {
    /// Whether what it is for is still in the game.
    pub fn is_there(&self, world: &World) -> bool {
        match self {
            Timer::Zone(_) | Timer::Shutdown(_) => true,
            Timer::Sound(sound) => sound.source().is_there(world),
            Timer::Decay(item) => world.item(item.item()).is_some(),
            Timer::Effect(lasting) => lasting.on(world).is_some(),
            Timer::Menu(timer) => timer.label().is_some(),
            Timer::Room(timer) => timer.is_there(world),
            Timer::Rite(rite) => rite.is_there(world),
        }
    }
}

impl Timer {
    fn is_of(&self, who: CharacterId, effect: EffectId) -> bool {
        matches!(self, Timer::Effect(one) if one.who == who && one.effect == effect)
    }
}

impl From<Waiting> for Timer {
    fn from(zone: Waiting) -> Timer {
        Timer::Zone(zone)
    }
}

impl From<Sounding> for Timer {
    fn from(sound: Sounding) -> Timer {
        Timer::Sound(sound)
    }
}

impl From<Decaying> for Timer {
    fn from(item: Decaying) -> Timer {
        Timer::Decay(item)
    }
}

impl From<Next> for Timer {
    fn from(next: Next) -> Timer {
        Timer::Shutdown(next)
    }
}

#[derive(Debug)]
enum News {
    /// This goes off after so many pulses.
    Begun(i32, Timer),
    /// After so many seconds of the clock.
    AfterSeconds(NonZeroU32, Performing),
    /// Effects have other names, and their timers go on.
    Moved(Moved),
}

/// The news for the heart, the oldest first.
#[derive(Debug, Default)]
pub(super) struct Begun(Vec<News>);

/// What waits belongs to one world. In a copy of that, which is only looked at, nothing does.
impl Clone for Begun {
    fn clone(&self) -> Begun {
        Begun::default()
    }
}

impl Begun {
    pub(super) fn effect(&mut self, who: CharacterId, effect: EffectId, pulses: i32) {
        let lasting = Timer::Effect(Lasting { who, effect });
        self.0.push(News::Begun(pulses, lasting));
    }

    pub(super) fn moved(&mut self, moved: Moved) {
        self.0.push(News::Moved(moved));
    }
}

impl World {
    /// This goes off after so many pulses: see [`Heart::in_pulses`]. Whoever makes a timer gives it to the
    /// world, and to nobody else.
    pub(crate) fn waits(&mut self, pulses: i32, what: impl Into<Timer>) {
        self.begun.0.push(News::Begun(pulses, what.into()));
    }

    pub(super) fn waits_seconds(&mut self, seconds: NonZeroU32, rite: Performing) {
        self.begun.0.push(News::AfterSeconds(seconds, rite));
    }
}

impl Heart<Timer> {
    /// The next thing to do in this pulse, or `None` when it is over: [`Heart::advance`] for a game. All that
    /// has begun since the last one has its timer now.
    pub fn next(&mut self, world: &mut World) -> Option<Event<Timer>> {
        self.hears(world);
        self.advance(|timer| timer.is_there(world))
    }

    /// All that has begun has its timer now, as before each [next](Heart::next) thing to do.
    pub fn hears(&mut self, world: &mut World) {
        for news in std::mem::take(&mut world.begun.0) {
            match news {
                News::Begun(pulses, what) => {
                    self.in_pulses(pulses, what);
                }
                News::AfterSeconds(seconds, rite) => {
                    // A renewed timer cannot already be due, even at the last time there is.
                    if self.now().0 == i64::MAX {
                        self.in_pulses(1, Timer::Rite(rite));
                    } else {
                        self.in_seconds(seconds, Timer::Rite(rite));
                    }
                }
                News::Moved(moved) => self.rename(|timer| {
                    if let Timer::Effect(Lasting { who, effect }) = timer {
                        (*who, *effect) = moved.now((*who, *effect));
                    }
                }),
            }
        }
    }

    /// Between callbacks, each active effect, rite and room current has its own timer. Report any
    /// difference for tests and a god who wants to know. The rest is in [`World::check`].
    pub fn check(&mut self, world: &mut World) -> Vec<String> {
        self.hears(world);
        let mut wrong = Vec::new();
        for (who, is) in world.characters() {
            for (effect, _) in is.causes().effects().list() {
                let timers = self.timers().waiting();
                let timers = timers.filter(|(_, what)| what.is_of(who, *effect));
                let timers = timers.count();
                if timers != 1 {
                    wrong.push(format!("{effect:?} on {who:?} has {timers} timers"));
                }
            }
        }
        let mut counts = std::collections::BTreeMap::new();
        for (_, what) in self.timers().waiting() {
            if let Timer::Rite(rite) = what {
                *counts.entry(rite.id()).or_insert(0usize) += 1;
            }
        }
        // A timer of an ended rite may still wait in the queue.
        for (id, _) in world.rites.iter() {
            let count = counts.get(&id).copied().unwrap_or_default();
            if count != 1 {
                wrong.push(format!("{id:?} has {count} timers"));
            }
        }
        wrong.extend(world.check_room_timers(self));
        wrong
    }
}
