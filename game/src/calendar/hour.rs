//! What happens in the game as an hour begins, and in which order: `weather_and_time`,
//! `another_hour` and `reset_time` of the C++ server.
//!
//! [`Calendar::advance`] hands out one [`Event`] after the other. The game does what the event
//! asks for, all of it, and then asks for the next. The order is:
//!
//! 1. The hour strikes, from 1 to 24. What belongs to this hour happens: the sun, the moon, the
//!    plants, disasters, pirates, the casino.
//! 2. The programs of monsters that wait for this hour run ([`Event::WeatherPrograms`]).
//! 3. The date moves on, and the moon with it. Only now is it hour 0 of the next day after a
//!    midnight. Players outdoors are told of a month that begins.
//! 4. The weather changes, by the month of the new date.
//!
//! The game loop then gives back hit points, mana and movement (`give_regens` in main.c), which
//! is not here.
//!
//! Until step 3 everything in the game sees the hour that struck, on the old day
//! ([`Calendar::shows`]). Each step draws its random numbers when it comes to it, because the game
//! draws from the same source for what it does in between, such as a program that throws dice.
//!
//! What happens to each character after the announcements is in [`crate::disasters`].

use std::collections::VecDeque;

use super::weather::{Report, Weather};
use super::{BeforeTheCalendar, Date, Month, Phase, Shown, Stroke, UnixTime};
use crate::random::Random;
use crate::telling::{Audience, Line};

/// What the game has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    Told(Announcement),
    /// A line for the server's log, which no player sees.
    Logged(&'static str),
    /// Plants may grow all over the world: `GrowPlants` in utility.c.
    PlantsGrow,
    /// It has been announced. Now it strikes, or not, each character in the game, monsters too:
    /// [`Disaster::strikes`].
    Disaster(Disaster),
    /// One change at the pier, in the order that the town crier will see it.
    Pier(AtPier),
    /// The casino's bank has this much more gold.
    CasinoEarns(i32),
    /// Every program that waits for this stroke, or for all of them, runs: for each character,
    /// from the last that came into the game to the first, `mprog_weather_trigger` and then
    /// `mprog_weather_trigger2`. A program for midnight waits for 24.
    WeatherPrograms(Stroke),
}

/// What players are told, by [`tell_all`](crate::telling::Telling::tell_all).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Announcement {
    pub to: Audience,
    /// With its end.
    pub line: Line<'static>,
}

fn told(to: Audience, text: &'static str) -> Event {
    Event::Told(Announcement {
        to,
        line: text.into(),
    })
}

fn told_in_colour(to: Audience, text: &'static str) -> Event {
    Event::Told(Announcement {
        to,
        line: Line::Colored(text.as_bytes()),
    })
}

/// Its number is what a god gives to `set disaster`.
#[cfg_attr(kani, derive(kani::Arbitrary))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Disaster {
    Earthquake = 1,
    Volcano = 2,
    LightningStorm = 3,
    Tornado = 4,
    DarkCloud = 5,
}

impl Disaster {
    pub const ALL: [Disaster; 5] = [
        Disaster::Earthquake,
        Disaster::Volcano,
        Disaster::LightningStorm,
        Disaster::Tornado,
        Disaster::DarkCloud,
    ];

    pub fn number(self) -> i32 {
        self as i32
    }

    /// Whether it strikes the next character: one in a thousand. The game asks this for each
    /// character, as each time a number is drawn. Nothing happens to one without a player who is
    /// connected, or indoors.
    pub fn strikes(self, random: &mut impl Random) -> bool {
        let unlucky = match self {
            Disaster::Earthquake => 419,
            Disaster::Volcano => 75,
            Disaster::LightningStorm => 745,
            Disaster::Tornado => 549,
            Disaster::DarkCloud => 727,
        };
        random.number(1, 1000) == unlucky
    }

    /// Of the numbers from 1 to 1000, the one that makes it happen in its hour.
    fn chance(self) -> i32 {
        match self {
            Disaster::Earthquake => 924,
            Disaster::Volcano => 50,
            Disaster::LightningStorm => 217,
            Disaster::Tornado => 514,
            Disaster::DarkCloud => 359,
        }
    }

    /// For the log, and for players everywhere, outdoors and indoors.
    fn announced(self) -> [Event; 4] {
        use Audience::*;
        let plain = |log, all, outdoors, indoors| {
            [
                Event::Logged(log),
                told(Everybody, all),
                told(Outdoors, outdoors),
                told(Indoors, indoors),
            ]
        };
        match self {
            Disaster::Earthquake => [
                Event::Logged("begin Earthquake"),
                told_in_colour(
                    Everybody,
                    "$CyThe earth starts to shake and rumble...$CN\n\r",
                ),
                told_in_colour(
                    Outdoors,
                    "$CrYou are hit by falling debris from above!$CN\n\r",
                ),
                told_in_colour(Indoors, "$CrYou hear the crash of falling debris!$CN\n\r"),
            ],
            Disaster::Volcano => plain(
                "begin Volcano effect",
                "A volcano erupts from hell below...\n\r",
                "You are belted with debis from a volcanoe!\n\r",
                "You hear the cries of people caught by the volcano!\n\r",
            ),
            Disaster::LightningStorm => plain(
                "begin Lightning Storm effect",
                "A lightning storm decends from the heavens above...\n\r",
                "You are zapped by the forces of a lightning storm!\n\r",
                "You hear the cries of people caught in the storm!\n\r",
            ),
            Disaster::Tornado => plain(
                "begin Tornado effect",
                "A tornado decends from the heavens above...\n\r",
                "You are sucked up into the forces of a tornado!\n\r",
                "You hear the cries of people caught in the tornado!\n\r",
            ),
            Disaster::DarkCloud => plain(
                "begin Dark Cloud effect",
                "A dark cloud decends from the heavens above...\n\r",
                "You are enveloped in a dark cloud!\n\r",
                "You hear the cries of people caught in the cloud!\n\r",
            ),
        }
    }
}

/// The ship makes a way east before anyone lands. Later the way goes and the crew stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AtPier {
    Ship(Option<Pirates>),
    Pirate,
}

/// A ship of pirates, by how hard it is to beat. Its number is what a god gives to `set pirate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pirates {
    Hard = 1,
    Easy = 2,
    Medium = 3,
}

impl Pirates {
    pub const ALL: [Pirates; 3] = [Pirates::Hard, Pirates::Easy, Pirates::Medium];

    /// The room on the pier where they land. The way to the ship leads east from it.
    pub const PIER: i32 = 3144;
    /// The number of each pirate among the monsters of the world.
    pub const MONSTER: i32 = 529;

    pub fn number(self) -> i32 {
        self as i32
    }

    /// Each ship has its own lucky number. A god's order counts at the same turn as that number.
    fn called(chance: i32, ordered: i32) -> Option<Pirates> {
        match (chance, ordered) {
            (5, _) | (_, 1) => Some(Pirates::Hard),
            (25, _) | (_, 2) => Some(Pirates::Easy),
            (50, _) | (_, 3) => Some(Pirates::Medium),
            _ => None,
        }
    }

    /// The first room of their ship.
    pub fn ship(self) -> i32 {
        match self {
            Pirates::Hard => 525,
            Pirates::Easy => 527,
            Pirates::Medium => 529,
        }
    }

    /// How many come to the pier when they land.
    pub fn landing(self) -> usize {
        4 + self.following()
    }

    /// How many more follow in the afternoon.
    pub fn following(self) -> usize {
        match self {
            Pirates::Hard => 3,
            Pirates::Medium => 2,
            Pirates::Easy => 1,
        }
    }
}

/// How far the hour has come. The date moves on when `Turn` is over, so in each part before that
/// the clock shows the stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// No hour is on its way.
    Between,
    /// A ship has landed, and the town crier has not seen it yet.
    Landed(Stroke),
    Programs(Stroke),
    Turn(Stroke),
    Weather,
    Over,
}

/// The game's date, and all that changes with the hour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    date: Date,
    part: Part,
    /// What this part of the hour has still to hand out. The next part waits for everything
    /// these events draw or do, including each pirate's arrival before the town crier speaks.
    events: VecDeque<Event>,
    pub weather: Weather,
    /// The number of the disaster that a god has ordered. One that names none stays, and does
    /// nothing.
    pub disaster_ordered: i32,
    disasters: i32,
    /// The same for pirates, or which ones are there.
    pub pirates_ordered: i32,
    pirates_are_here: bool,
    pirate_visits: i32,
}

impl Calendar {
    /// The calendar of a server that starts at this time: `reset_time` in db.c.
    pub fn start(now: UnixTime, random: &mut impl Random) -> Result<Calendar, BeforeTheCalendar> {
        let date = Date::at(now)?;
        Ok(Calendar {
            date,
            part: Part::Between,
            events: VecDeque::new(),
            weather: Weather::at_a_start(date.month(), random),
            disaster_ordered: 0,
            disasters: 0,
            pirates_ordered: 0,
            pirates_are_here: false,
            pirate_visits: 0,
        })
    }

    /// The next thing that happens in this hour, or `None` when the hour is over. The call after
    /// that begins the next hour.
    ///
    /// `can_land` says whether the world has the rooms that pirates need: [`Pirates::PIER`] and
    /// [`Pirates::ship`].
    pub fn advance(
        &mut self,
        random: &mut impl Random,
        can_land: impl Fn(Pirates) -> bool,
    ) -> Option<Event> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Some(event);
            }
            self.part = match self.part {
                Part::Between => {
                    let stroke = Stroke::after(self.date);
                    if self.strike(stroke, random, &can_land) {
                        Part::Landed(stroke)
                    } else {
                        Part::Programs(stroke)
                    }
                }
                Part::Landed(stroke) => {
                    self.tell(match random.number(1, 2) {
                        1 => {
                            "The Town Crier shouts 'Oh no! The pirates have docked to raid all of Sanctuary!'\n\r"
                        }
                        _ => {
                            "The Town Crier shouts 'Alert!  A pirate ship has been spotted at the pier!!'\n\r"
                        }
                    });
                    Part::Programs(stroke)
                }
                Part::Programs(stroke) => {
                    self.events.push_back(Event::WeatherPrograms(stroke));
                    Part::Turn(stroke)
                }
                Part::Turn(_) => {
                    self.turn();
                    Part::Weather
                }
                Part::Weather => {
                    if let Some(text) = self.weather.another_hour(self.date.month(), random) {
                        self.tell_outdoors(text);
                    }
                    Part::Over
                }
                Part::Over => {
                    self.part = Part::Between;
                    return None;
                }
            }
        }
    }

    /// What the game's clock shows now, to players, monsters and programs alike.
    pub fn shows(&self) -> Shown {
        let stroke = match self.part {
            Part::Landed(stroke) | Part::Programs(stroke) | Part::Turn(stroke) => Some(stroke),
            Part::Between | Part::Weather | Part::Over => None,
        };
        Shown {
            date: self.date,
            stroke,
        }
    }

    /// Both the weather command and the map see the same stroke of the hour.
    pub fn report(&self) -> Report {
        let now = self.shows();
        Report {
            sunlight: now.sunlight(),
            sky: self.weather.sky(),
            month: now.month(),
            warm_wind: self.weather.change() >= 0,
        }
    }

    /// How many disasters there were since the server started.
    pub fn disasters(&self) -> i32 {
        self.disasters
    }

    pub fn pirates_are_here(&self) -> bool {
        self.pirates_are_here
    }

    /// How many ships have come and gone since the server started.
    pub fn pirate_visits(&self) -> i32 {
        self.pirate_visits
    }

    fn tell(&mut self, text: &'static str) {
        self.events.push_back(told(Audience::Everybody, text));
    }

    fn tell_outdoors(&mut self, text: &'static str) {
        self.events.push_back(told(Audience::Outdoors, text));
    }

    /// The end of the hour that struck: the date moves on.
    fn turn(&mut self) {
        let month = self.date.month();
        self.date = self.date.next();
        if self.date.month() != month {
            self.tell_outdoors(begins(self.date.month()));
        }
    }

    /// What belongs to this hour of the day. Answers whether a ship has landed.
    fn strike(
        &mut self,
        stroke: Stroke,
        random: &mut impl Random,
        can_land: impl Fn(Pirates) -> bool,
    ) -> bool {
        match stroke.number() {
            1 => self.perhaps(Disaster::DarkCloud, random),
            2 => self.perhaps(Disaster::Volcano, random),
            3 => {
                self.tell_outdoors("The moon sets behind some distant clouds.\n\r");
                self.events.push_back(Event::PlantsGrow);
            }
            4 => return self.a_ship_comes(random, can_land),
            5 => {
                self.tell_outdoors("The sun rises in the eastern horizon.\n\r");
            }
            6 => self.about_the_pirates(
                random,
                &[
                    "The Mayor shouts 'Please help us defeat the pirates at the piers!'\n\r",
                    "The Mayor shouts 'Save the city, citizens of Sanctuary!!'\n\r",
                ],
                &[
                    "The Mayor shouts 'These pirates are mean and nasty!'\n\r",
                    "The Mayor shouts 'Citizens of Sanctuary!  We must defeat these wretched pirates!'\n\r",
                ],
            ),
            7 => {
                self.tell_outdoors("A new day of adventure has begun.\n\r");
            }
            8 => self.about_the_pirates(
                random,
                &[
                    "The Town Crier shouts 'Alert!  Alert!  The pirates at the pier are going to loot the city!'\n\r",
                ],
                &["The Town Crier shouts 'Help us defeat the pirates at the pier!!'\n\r"],
            ),
            9 => {
                if random.number(1, 7) == 1 {
                    self.the_casino_calls(
                        " $CgThe Casino owner$CN shouts, 'Come try the CASINO!'\n\r",
                        150_000,
                    );
                }
            }
            10 => {
                if random.number(1, 1000) > 989 {
                    self.events.push_back(told_in_colour(
                        Audience::Everybody,
                        "$CrYou feel the earth rumble!$CN\n\r",
                    ));
                }
            }
            11 => self.perhaps(Disaster::Earthquake, random),
            12 => self.tell_outdoors("As the sun peaks, you realize that it is noon.\n\r"),
            13 => {
                if self.pirates_are_here {
                    self.tell(
                        "Save Sanctuary from the pirates that have landed at the end of the pier!\n\r",
                    );
                }
            }
            14 => {
                if random.number(1, 40) < 6 {
                    self.tell("READ THE TWSTORY!\n\r");
                }
            }
            15 => {
                self.about_the_pirates(
                    random,
                    &[
                        "The bank teller shouts 'Help! Help!  One of the pirates is trying to rob the bank!'\n\r",
                    ],
                    &[
                        "The bank teller shouts 'Argh! One of these pirates is trying to steal my gold!'\n\r",
                    ],
                );
                self.more_pirates();
            }
            16 => {
                if random.number(1, 7) == 2 {
                    self.the_casino_calls(
                        "$CgCasino owner$CN shouts, 'I stole gold!! Come and gamble yours'\n\r",
                        136_850,
                    );
                }
            }
            17 => self.about_the_pirates(
                random,
                &["The Mayor shouts 'Are the pirates still at the pier?!  HELP!!'\n\r"],
                &[
                    "The Town Crier shouts 'The pirate ship is still docked at the pier!  Help!'\n\r",
                ],
            ),
            18 => {
                self.tell_outdoors(
                    "The sun slowly disappears behind the Dragon Spine mountains to the west.\n\r",
                );
            }
            20 => {
                self.tell_outdoors(
                    "The night has begun, spreading darkness throughout the land.\n\r",
                );
                self.events.push_back(Event::PlantsGrow);
            }
            21 => self.the_ship_leaves(random),
            22 => self.tell_outdoors(rises(self.date.moon().phase())),
            23 => self.perhaps(Disaster::LightningStorm, random),
            24 => self.perhaps(Disaster::Tornado, random),
            _ => {}
        }
        false
    }

    /// A disaster happens in its hour if a god has ordered it, or else once in a thousand days.
    fn perhaps(&mut self, disaster: Disaster, random: &mut impl Random) {
        // The number is drawn in any case.
        let by_chance = random.number(1, 1000) == disaster.chance();
        if by_chance || self.disaster_ordered == disaster.number() {
            self.disaster_ordered = 0;
            self.disasters += 1;
            self.events.extend(disaster.announced());
            self.events.push_back(Event::Disaster(disaster));
        }
    }

    /// Pirates come if a god has ordered them, or else on one of fifty days for each kind.
    fn a_ship_comes(
        &mut self,
        random: &mut impl Random,
        can_land: impl Fn(Pirates) -> bool,
    ) -> bool {
        let chance = random.number(1, 50);
        let Some(pirates) = Pirates::called(chance, self.pirates_ordered) else {
            return false;
        };
        // If they cannot land, they try again on the next day.
        self.pirates_ordered = pirates.number();
        if self.pirates_are_here || !can_land(pirates) {
            return false;
        }
        self.pirates_are_here = true;
        self.events
            .push_back(Event::Logged("Making pirate ship city entrance."));
        self.events
            .push_back(Event::Pier(AtPier::Ship(Some(pirates))));
        self.crew(pirates.landing());
        true
    }

    /// While pirates are here, players everywhere are told the one or the other.
    fn about_the_pirates(
        &mut self,
        random: &mut impl Random,
        one: &[&'static str],
        other: &[&'static str],
    ) {
        if self.pirates_are_here {
            let texts = if random.number(1, 2) == 1 { one } else { other };
            texts.iter().for_each(|text| self.tell(text));
        }
    }

    fn crew(&mut self, how_many: usize) {
        self.events
            .extend(std::iter::repeat_n(Event::Pier(AtPier::Pirate), how_many));
    }

    fn more_pirates(&mut self) {
        // A god may have given another number since they came, and then that one counts.
        if self.pirates_are_here {
            let kind = Pirates::ALL
                .into_iter()
                .find(|pirates| pirates.number() == self.pirates_ordered);
            let kind = kind.unwrap_or(Pirates::Easy);
            self.crew(kind.following());
        }
    }

    fn the_ship_leaves(&mut self, random: &mut impl Random) {
        self.about_the_pirates(
            random,
            &[
                "The Town Crier shouts 'The pirate ship has finally departed from the pier!'\n\r",
                "The Mayor shouts 'Thank the Heavens above!'\n\r",
            ],
            &[
                "The Town Crier shouts 'The pirates have finally left our peaceful city!'\n\r",
                "The Mayor shouts 'Praise the citizens of Sanctuary!'\n\r",
            ],
        );
        if self.pirates_are_here {
            self.events
                .push_back(Event::Logged("Deleting pirate ship entrance"));
            self.events.push_back(Event::Pier(AtPier::Ship(None)));
            self.pirates_are_here = false;
            self.pirates_ordered = 0;
            self.pirate_visits += 1;
        }
    }

    fn the_casino_calls(&mut self, text: &'static str, earns: i32) {
        self.events
            .push_back(told_in_colour(Audience::Everybody, text));
        self.events.push_back(Event::CasinoEarns(earns));
    }
}

/// What players outdoors read as the moon rises.
fn rises(phase: Phase) -> &'static str {
    match phase {
        Phase::New => "The new moon rises in the eastern horizon.\n\r",
        Phase::Waxing => "The waxing moon rises in the eastern horizon.\n\r",
        Phase::Full => "The full moon rises in the eastern horizon.\n\r",
        Phase::Waning => "The waning moon rises in the eastern horizon.\n\r",
    }
}

/// What players outdoors read as a month begins: `GetMonth` in weather.c.
fn begins(month: Month) -> &'static str {
    match month {
        Month::Breen | Month::Andaria => " A biting wind blows\n\r",
        Month::Moruthus => " It is very cold \n\r",
        Month::Drellan => " It is chilly outside \n\r",
        Month::Eseris => " It starts to get a little windy \n\r",
        Month::Sperraz => " The flowers start to bloom \n\r",
        Month::Hespar => " It is warm and humid. \n\r",
        Month::Languel | Month::Produr | Month::Gethur => " The air is getting chilly \n\r",
        Month::Escharia => " The leaves start to change colors. \n\r",
        Month::Volanr => " It starts to get cold \n\r",
    }
}

#[cfg(kani)]
mod proofs {
    use super::Pirates;

    /// A ship's draw and the order for it have the same priority, hard before easy before medium.
    #[kani::proof]
    fn one_ship_wins_even_with_two_calls() {
        let chance: i32 = kani::any();
        kani::assume((1..=50).contains(&chance));
        let order: i32 = kani::any();
        let hard = chance == 5 || order == 1;
        let easy = chance == 25 || order == 2;
        let medium = chance == 50 || order == 3;
        let chosen = Pirates::called(chance, order);
        let ship = chosen.map(Pirates::ship);
        assert_eq!(ship.is_some(), hard || easy || medium);
        assert_eq!(ship == Some(525), hard);
        assert_eq!(ship == Some(527), !hard && easy);
        assert_eq!(ship == Some(529), !hard && !easy && medium);
        if let Some(kind) = chosen {
            let crew = (kind.landing(), kind.following());
            assert!(match kind.number() {
                1 => crew == (7, 3) && ship == Some(525),
                2 => crew == (5, 1) && ship == Some(527),
                3 => crew == (6, 2) && ship == Some(529),
                _ => false,
            });
        }
        kani::cover!(
            chance == 5 && order == 2 && ship == Some(525),
            "hard beats an order"
        );
        kani::cover!(
            chance == 25 && order == 3 && ship == Some(527),
            "easy beats an order"
        );
        kani::cover!(
            chance == 50 && order == 1 && ship == Some(525),
            "the order wins"
        );
        kani::cover!(order == 3 && ship == Some(529), "medium comes");
        kani::cover!(ship.is_none(), "a quiet morning");
    }
}
