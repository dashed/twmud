//! Whoever controls the weather: `cast_control_weather` in spells.c.

use super::working::{Around, Magic, is_around, reads};
use crate::calendar::weather::Sky;
use crate::commands::first_that_counts;
use crate::telling::{Audience, Telling};
use crate::world::live::CharacterId;

/// It gets better or worse by a step, and whoever is outdoors reads so, wherever they are.
///
/// Where it is cloudy and gets worse, it takes two steps at once. Whoever is indoors reads that they
/// should not be, and it changes all the same.
pub(super) fn change(stage: &mut impl Magic, caster: CharacterId, words: &[u8]) {
    let (word, _) = first_that_counts(words);
    let is_better = match &word[..] {
        b"better" => true,
        b"worse" => false,
        _ => return reads(stage, caster, "Do you want it to get better or worse?\n\r"),
    };
    if !is_around(stage, caster, Around::Outdoors) {
        reads(stage, caster, "You need to be outside.\n\r");
    }
    let rain = |stage: &mut _| {
        let (rains, snows) = ("It starts to rain.\n\r", "It starts to snow. \n\r");
        becomes(stage, Sky::Raining, rains, snows);
    };
    let storm = |stage: &mut _| {
        let rains = "You are caught in lightning storm.\n\r";
        let snows = "You are caught in a blizzard. \n\r";
        becomes(stage, Sky::Lightning, rains, snows);
    };
    match (is_better, stage.sky()) {
        (true, Sky::Cloudless) | (false, Sky::Lightning) => (),
        (true, Sky::Cloudy) => {
            let text = "The clouds disappear.\n\r";
            becomes(stage, Sky::Cloudless, text, text);
        }
        (true, Sky::Raining) => {
            let rains = "The rain has stopped.\n\r";
            let snows = "The snow has stopped. \n\r";
            becomes(stage, Sky::Cloudy, rains, snows);
        }
        (true, Sky::Lightning) => {
            let rains = "The lightning has gone, but it is still raining.\n\r";
            let snows = "The blizzard is over, but it is still snowing.\n\r";
            becomes(stage, Sky::Raining, rains, snows);
        }
        (false, Sky::Cloudless) => {
            let text = "The sky is getting cloudy.\n\r";
            becomes(stage, Sky::Cloudy, text, text);
        }
        (false, Sky::Cloudy) => {
            rain(stage);
            storm(stage);
        }
        (false, Sky::Raining) => storm(stage),
    }
}

/// One of the two is for the months in which it snows.
fn becomes(stage: &mut impl Magic, sky: Sky, rains: &'static str, snows: &'static str) {
    let text = if stage.is_warm() { rains } else { snows };
    stage.tell_all(text, Audience::Outdoors);
    stage.set_sky(sky);
}
