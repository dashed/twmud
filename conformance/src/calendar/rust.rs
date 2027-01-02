//! `game::calendar`, in a world that does what the one in `drive/calendar.c` does. It answers in the
//! same words as the C++ clock, so what the two say can be compared as it is.

use game::calendar::hour::{AtPier, Calendar, Event, Pirates};
use game::calendar::weather::Sky;
use game::calendar::{Shown, Sunlight, UnixTime};
use game::pulse::Heart;
use game::random::Random;
use game::random::generators::Generators;
use game::telling::{Audience, Line};
use game::world::live::money::house_takes;

use super::{Answer, Clock, HOUR, Note, State, When};

const SKIES: [Sky; 4] = [Sky::Cloudless, Sky::Cloudy, Sky::Raining, Sky::Lightning];

pub(crate) fn number_of(sky: Sky) -> i64 {
    SKIES.iter().position(|s| *s == sky).unwrap() as i64
}

/// Where a random number comes from: first those that were given, and then a generator that
/// both sides have, or the two of the game.
#[derive(Clone, Debug, Default)]
struct Chance {
    given: std::collections::VecDeque<i64>,
    state: u64,
    drawn: i64,
    real: Option<Generators>,
}

impl Chance {
    /// `random` in drive/calendar.c.
    fn random(&mut self) -> i64 {
        self.drawn += 1;
        if let Some(real) = &mut self.real {
            return real.library.draw().into();
        }
        self.given.pop_front().unwrap_or_else(|| {
            self.state = self
                .state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.state >> 33) as i64
        })
    }
}

/// A mistake that a game around `game::calendar` could make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    None,
    /// It gives the programs of monsters the hour of the day, 0 to 23, and not the stroke. The
    /// date that players see stays right.
    MidnightIsHour0,
}

/// The clock of the Rust server.
pub struct Rust {
    calendar: Option<Calendar>,
    unix: i64,
    pier: bool,
    mistake: Mistake,
    world: World,
}

/// The world of drive/calendar.c.
#[derive(Default)]
struct World {
    chance: Chance,
    notes: Vec<Note>,
    casino: i64,
    /// Where the way from the pier leads.
    way: Option<i32>,
}

impl World {
    fn note(&mut self, shown: Option<When>, what: &str, with: String) {
        self.notes.push(Note {
            shown,
            what: what.into(),
            with,
        });
    }
}

impl Random for World {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.note(None, "number", format!("{from} {to}"));
        if let Some(real) = &mut self.chance.real {
            self.chance.drawn += 1;
            return real.number(from, to);
        }
        (self.chance.random() % i64::from(to - from + 1)) as i32 + from
    }

    fn dice(&mut self, count: i32, sides: i32) -> i32 {
        self.note(None, "dice", format!("{count} {sides}"));
        if let Some(real) = &mut self.chance.real {
            self.chance.drawn += i64::from(count);
            return real.dice(count, sides);
        }
        (0..count)
            .map(|_| (self.chance.random() % i64::from(sides)) as i32 + 1)
            .sum()
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("nothing in weather.c draws from the other generator")
    }
}

impl Rust {
    pub fn new(mistake: Mistake) -> Rust {
        Rust {
            calendar: None,
            unix: 0,
            pier: false,
            mistake,
            world: World::default(),
        }
    }

    pub fn calendar(&mut self) -> &mut Calendar {
        self.calendar.as_mut().expect("a server that has started")
    }

    /// Do what `event` asks for, as the program does, with the same notes.
    fn happens(&mut self, event: Event) {
        let shown = Some(when(self.calendar().shows()));
        let world = &mut self.world;
        match event {
            Event::Told(told) => {
                let to = match told.to {
                    Audience::Everybody => "all",
                    Audience::Outdoors => "outdoor",
                    Audience::Indoors => "indoor",
                    Audience::EvenWriters | Audience::AllBut(_) => {
                        unreachable!("the calendar speaks to nobody else")
                    }
                };
                let (text, coloured) = match told.line {
                    Line::Plain(text) => (text, ""),
                    Line::Colored(text) => (text, "_formatted"),
                };
                let text = escaped(str::from_utf8(text).unwrap());
                world.note(shown, &format!("send_to_{to}{coloured}"), text);
            }
            Event::Logged(line) => world.note(shown, "slog", line.into()),
            Event::PlantsGrow => {
                world.note(shown, "GrowPlants", String::new());
                world.chance.random();
            }
            // The player and the monster.
            Event::Disaster(disaster) => {
                for _ in 0..2 {
                    disaster.strikes(world);
                }
            }
            Event::Pier(AtPier::Ship(ship)) => world.way = ship.map(Pirates::ship),
            Event::Pier(AtPier::Pirate) => world.a_pirate_comes(shown),
            Event::CasinoEarns(gold) => {
                let has = i32::try_from(world.casino).expect("a capped balance");
                let coins = u32::try_from(gold).expect("the hour gives gold");
                world.casino += i64::from(house_takes(has, coins));
            }
            Event::WeatherPrograms(stroke) => {
                let hour = match self.mistake {
                    Mistake::None => stroke.number(),
                    Mistake::MidnightIsHour0 => stroke.number() % 24,
                };
                for who in ["player", "monster"] {
                    for kind in ["mprog_weather_trigger", "mprog_weather_trigger2"] {
                        world.note(shown, kind, format!("{who} {hour}"));
                        world.chance.random();
                    }
                }
            }
        }
    }

    fn state(&mut self) -> State {
        let (unix, casino) = (self.unix, self.world.casino);
        let way_to_the_ship = self.world.way.is_some();
        let drawn = std::mem::take(&mut self.world.chance.drawn);
        let calendar = self.calendar();
        // A server that starts now has the calendar of this one, but for the weather.
        let mut chance = World::default();
        let started = Calendar::start(UnixTime(unix), &mut chance).expect("a time after the first");
        let heart = Heart::<()>::start(UnixTime(unix));
        State {
            unix,
            date: when(calendar.shows()),
            sky: sky(calendar.shows()),
            at_a_start: (when(started.shows()), sky(started.shows())),
            pulse_at_a_start: heart.tick().of_the_hour().number().into(),
            weather: [
                calendar.weather.pressure().into(),
                calendar.weather.change().into(),
                number_of(calendar.weather.sky()),
            ],
            town: [
                calendar.disaster_ordered.into(),
                calendar.disasters().into(),
                calendar.pirates_ordered.into(),
                calendar.pirates_are_here().into(),
                calendar.pirate_visits().into(),
            ],
            casino,
            way_to_the_ship,
            drawn,
            time: escaped(&calendar.shows().to_string()),
        }
    }
}

impl World {
    fn a_pirate_comes(&mut self, shown: Option<When>) {
        let way = self.way.unwrap_or(-1);
        let monster = Pirates::MONSTER;
        self.note(shown, "make_mobile", format!("{monster} {way}"));
        self.chance.random();
        self.note(shown, "char_to_room", Pirates::PIER.to_string());
    }
}

fn when(shown: Shown) -> When {
    [
        shown.hour().into(),
        shown.day().into(),
        shown.month().number().into(),
        shown.year().into(),
    ]
}

fn sky(shown: Shown) -> [i64; 2] {
    [shown.moon().stage().into(), sunlight(shown.sunlight())]
}

pub(crate) fn sunlight(light: Sunlight) -> i64 {
    match light {
        Sunlight::Dark => 0,
        Sunlight::Rise => 1,
        Sunlight::Light => 2,
        Sunlight::Set => 3,
    }
}

fn escaped(text: &str) -> String {
    text.replace('\n', "\\n").replace('\r', "\\r")
}

impl Rust {
    /// Follow the same orders in a real world while recording the notes of the calendar driver.
    pub fn at_pier(&mut self, first: &[i64], mut see: impl FnMut(AtPier)) -> Answer {
        self.unix += HOUR;
        self.world.chance.given = first.iter().copied().collect();
        let pier = self.pier;
        loop {
            let calendar = self.calendar.as_mut().expect("a server that has started");
            let Some(event) = calendar.advance(&mut self.world, |_| pier) else {
                break;
            };
            if let Event::Pier(at) = event {
                see(at);
            }
            self.happens(event);
        }
        self.world.chance.given.clear();
        Answer {
            notes: std::mem::take(&mut self.world.notes),
            state: self.state(),
        }
    }

    fn starts(&mut self, unix: i64, chance: Chance) -> State {
        self.unix = unix;
        self.world.chance = chance;
        self.world.casino = 300_000;
        self.world.way = None;
        let started = Calendar::start(UnixTime(unix), &mut self.world);
        self.calendar = Some(started.unwrap_or_else(|e| panic!("{e}")));
        self.world.notes.clear();
        self.state()
    }
}

/// What the rest of the game draws between the hours, in a server that was started with
/// [`Clock::serve`].
impl Random for Rust {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        let real = self.world.chance.real.as_mut();
        real.expect("the game's generators").number(from, to)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        let real = self.world.chance.real.as_mut();
        real.expect("the game's generators").number_range(from, to)
    }
}

impl Clock for Rust {
    fn start(&mut self, unix: i64, seed: u64) -> State {
        let chance = Chance {
            state: seed,
            ..Chance::default()
        };
        self.starts(unix, chance)
    }

    fn serve(&mut self, unix: i64) -> State {
        let chance = Chance {
            real: Some(Generators::at(UnixTime(unix))),
            ..Chance::default()
        };
        self.starts(unix, chance)
    }

    fn hour(&mut self, first: &[i64]) -> Answer {
        self.at_pier(first, |_| {})
    }

    fn order_disaster(&mut self, number: i32) {
        self.calendar().disaster_ordered = number;
    }

    fn order_pirates(&mut self, number: i32) {
        self.calendar().pirates_ordered = number;
    }

    fn set_sky(&mut self, number: i32) {
        self.calendar().weather.set_sky(SKIES[number as usize]);
    }

    fn set_pier(&mut self, there: bool) {
        self.pier = there;
        // The way goes with the room.
        self.world.way = self.world.way.filter(|_| there);
    }
}
