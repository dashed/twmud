//! The weather: `weather_change` and `ChangeWeather` in weather.c.

use super::{Month, Sunlight};
use crate::random::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sky {
    Cloudless,
    Cloudy,
    /// Or snowing: [`it_rains`].
    Raining,
    Lightning,
}

/// One observation at the hour the player sees. No dice are rolled when
/// a player asks again or a client checks for a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub sunlight: Sunlight,
    pub sky: Sky,
    pub month: Month,
    pub warm_wind: bool,
}

/// A short name for the map and the same condition in a sentence.
pub struct Condition {
    pub name: &'static str,
    pub words: &'static str,
}

impl Report {
    pub fn condition(self) -> Condition {
        let (name, words) = match self.sky {
            Sky::Cloudless => ("clear", "cloudless"),
            Sky::Cloudy => ("cloudy", "cloudy"),
            Sky::Raining if it_rains(self.month) => ("rain", "rainy"),
            Sky::Raining => ("snow", "snowy"),
            Sky::Lightning if it_rains(self.month) => ("storm", "lit by flashes of lightning"),
            Sky::Lightning => ("blizzard", "white with blowing snow"),
        };
        Condition { name, words }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Weather {
    /// From 960 to 1040.
    pressure: i32,
    /// How fast the pressure rises, from -8 to 12.
    change: i32,
    sky: Sky,
}

impl Weather {
    /// The weather when a server starts, with one draw: `reset_time` in db.c.
    pub(super) fn at_a_start(month: Month, random: &mut impl Random) -> Weather {
        let most = match month {
            Month::Languel | Month::Produr | Month::Gethur | Month::Escharia => 50,
            _ => 80,
        };
        let pressure = 960 + random.dice(1, most);
        let sky = match pressure {
            ..=980 => Sky::Lightning,
            981..=1000 => Sky::Raining,
            1001..=1020 => Sky::Cloudy,
            1021.. => Sky::Cloudless,
        };
        Weather {
            pressure,
            change: 0,
            sky,
        }
    }

    pub fn pressure(self) -> i32 {
        self.pressure
    }

    pub fn change(self) -> i32 {
        self.change
    }

    pub fn sky(self) -> Sky {
        self.sky
    }

    /// Another sky, as the spell that controls the weather makes it. The pressure stays.
    pub fn set_sky(&mut self, sky: Sky) {
        self.sky = sky;
    }

    /// An hour's change, and what players outdoors are told of it. It draws dice of 1d4, 2d6 and
    /// 2d6, and one more 1d4 where the sky may change or not.
    pub(super) fn another_hour(
        &mut self,
        month: Month,
        random: &mut impl Random,
    ) -> Option<&'static str> {
        let high = match month {
            Month::Gethur | Month::Escharia | Month::Volanr => 985,
            _ => 1015,
        };
        let towards = if self.pressure > high { -2 } else { 2 };
        let pull = random.dice(1, 4) * towards;
        let up = random.dice(2, 6);
        let down = random.dice(2, 6);
        self.change = (self.change + pull + up - down).clamp(-8, 12);
        self.pressure = (self.pressure + self.change).clamp(960, 1040);

        let mut perhaps = || random.dice(1, 4) == 1;
        let sky = match (self.sky, self.pressure) {
            (Sky::Cloudless, ..990) => Sky::Cloudy,
            (Sky::Cloudless, 990..1010) if perhaps() => Sky::Cloudy,
            (Sky::Cloudy, ..970) => Sky::Raining,
            (Sky::Cloudy, 970..990) if perhaps() => Sky::Raining,
            (Sky::Cloudy, 1031..) if perhaps() => Sky::Cloudless,
            (Sky::Raining, ..970) if perhaps() => Sky::Lightning,
            (Sky::Raining, 1031..) => Sky::Cloudy,
            (Sky::Raining, 1011..1031) if perhaps() => Sky::Cloudy,
            (Sky::Lightning, 1011..) => Sky::Raining,
            (Sky::Lightning, 991..1011) if perhaps() => Sky::Raining,
            (sky, _) => sky,
        };
        let told = told(self.sky, sky, month);
        self.sky = sky;
        told
    }
}

/// Whether it rains in this month, or else snows: `it_rains` in weather.c.
pub fn it_rains(month: Month) -> bool {
    (Month::Eseris..=Month::Escharia).contains(&month)
}

/// What players outdoors read when the sky changes.
fn told(from: Sky, to: Sky, month: Month) -> Option<&'static str> {
    let rains = it_rains(month);
    Some(match (from, to) {
        (Sky::Cloudless, Sky::Cloudy) => "The sky is getting cloudy.\n\r",
        (Sky::Cloudy, Sky::Cloudless) => "The clouds disappear and the sky becomes empty.\n\r",
        (Sky::Cloudy, Sky::Raining) if rains => "It starts to rain.\n\r",
        (Sky::Cloudy, Sky::Raining) => {
            "It starts to snow and soon a white blanket covers the earth.\n\r"
        }
        (Sky::Raining, Sky::Lightning) if rains => {
            "You are caught in a ferocious lightning storm.\n\r"
        }
        (Sky::Raining, Sky::Lightning) => {
            "You feel extremely cold as you are caught in a blizzard.\n\r"
        }
        (Sky::Raining, Sky::Cloudy) if rains => {
            "The rain has stopped, leaving the ground wet and muddy.\n\r"
        }
        (Sky::Raining, Sky::Cloudy) => "The snow has finally stopped.\n\r",
        (Sky::Lightning, Sky::Raining) if rains => {
            "The lightning has gone, but it is still raining.\n\r"
        }
        (Sky::Lightning, Sky::Raining) => "The blizzard is over, but it is still snowing.\n\r",
        _ => return None,
    })
}
