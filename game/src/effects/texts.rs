//! What somebody reads when an effect on them ends: `spell_wear_off_msg` in constants.c.

use crate::channels::log::all_gods_read;
use std::fmt;

use crate::following;
use crate::telling::{Stage, Telling};
use crate::world::live::CharacterId;
use crate::world::live::due::Ended;

/// An effect has worn off whose spell or skill makes none, so nobody wrote what is read then. It
/// may be from an old save. The player reads nothing, and this is for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoText(pub i16);

impl fmt::Display for NoText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let NoText(of) = self;
        write!(
            f,
            "Spell {of} wore off and has no text for it: please report."
        )
    }
}

/// An effect has ended by itself, and whoever was under it reads so: `affect_event` in handler.c.
/// Whoever was charmed is free, and the others read of that as well. Whom a stun has left has to
/// [fight on](Ended::effect).
pub(crate) fn tell(stage: &mut impl Stage, who: CharacterId, ended: &Ended) {
    if let Some(first) = ended.first {
        stage.tell(who, first);
    }
    match &ended.text {
        Some(Ok(text)) => stage.tell(who, [text, "\n\r"].concat().as_bytes()),
        Some(Err(no_text)) => all_gods_read(stage, &no_text.to_string()),
        None => (),
    }
    if let Some(leader) = ended.followed {
        following::is_free(stage, who, leader);
    }
}

/// What is read when the last effect of a spell or skill ends, without the end of the line.
pub const fn text(of: i16) -> Result<&'static str, NoText> {
    Ok(match of {
        1 => "Your armor spell fades.",
        3 => "Your bless spell fades .",
        4 => "You are no longer blind.",
        7 => "You feel more independent.",
        17 => "The curse has been removed.",
        19 => "Your detect invisibility fades.",
        29 => "Your invisibility wears off and you feel exposed.",
        33 => "You recover from the poisoning.",
        36 => "The white aura around your body fades.",
        38 => "You feel fully rested after your involuntary sleep.",
        39 => "Your strength seems to wain.",
        44 => "You feel less aware of your suroundings.",
        45 => "You feel less sneaky now.",
        46 => "You don't feel well hidden anymore.",
        51 => "Your stunned state wears off.",
        54 => "Your ability to see in the dark wears off.",
        56 => "The regenerative force surrounding you fades away.",
        59 => "You feel stronger now.",
        62 => "Your perceptiveness of other beings fades.",
        64 => "You feel freedom of movement.",
        68 => "You feel a tightness at your throat.",
        69 => "You feel heavier as your flying ability leaves you.",
        73 => "Your shield of protection flickers, and then disappears.",
        76 => "You feel more independent.",
        79 => "Your skin loses its petrified properties.",
        80 => "You no longer blend in with the surrounding foliage.",
        81 => "The red glow around your body fades.",
        84 => "Your fire ward wears off.",
        86 => "Your cold ward wears off.",
        92 => "Your skin returns to normal.",
        93 => "You feel more independent.",
        94 => "You lose your clarity of vision.",
        96 => "You don't feel so vulnerable anymore.",
        102 => "You feel more independent.",
        105 => "Your electric ward wears off.",
        106 => "The sticky web around your feet dissolves into an ooze on the ground.",
        107 => "You lose your minor tracking ability.",
        108 => "Your major tracking ability fades away.",
        121 => "The winds set you back down on the ground.",
        125 => "You feel more independent.",
        130 => "The trance lifts, and your mind is your own again.",
        131 => "Your meditative state wears off.",
        133 => "Your adrenalin rush fades away.",
        136 => "You fade back into visibility.",
        139 => "Your shroud of illusion fades away.",
        140 => "You feel more independent.",
        141 => "Your energy ward wears off.",
        142 => "Your great sight abandons you.",
        143 => "Your spell shield wears off.",
        154 => "Your stunned state wears off.",
        158 => "You settle back down to the ground.",
        163 => "Your acid ward wears off.",
        164 => "Your fists return to normal.",
        165 => "Your arms and hands melt and shift, returning to normal.",
        166 => "You become visible as your skin returns to normal.",
        169 => "You return to your original form.",
        172 => "Your armor plating returns to normal skin.",
        176 => "Your extra arms melt back into your body.",
        190 => "Your stunned state wears off.",
        196 => "The continual light wears off?",
        197 => "The continual darkness wears off?",
        201 => "Your wings melt back into your body.",
        202 => "Your gills dissolve.",
        204 => "Your need to sleep dissapates",
        205 => "You feel as if you could speak again",
        206 => "You no longer feel afraid",
        207 => "You drift back down to the ground",
        208 => "You stop blurring.",
        209 => "You feel more independent.",
        211 => "You feel less motivated.",
        212 => "Your body returns to its normal speed.",
        213 => "Your despair falls away.",
        214 => "You don't feel so fast anymore.",
        222 => "Your electric shield fizzles away",
        223 => "The air around you is warmer",
        224 => "Your shield of poison faded away",
        225 => "Your shield of energy dissipates",
        226 => "Your shield of vampires dissappears",
        227 => "The collection of mana around you disperses",
        231 => "Your shield of acid subsides",
        329 => "Your psycis shield of tolerance cracks and breaks away!",
        330 => "The dark clouds seem to have moved on! Feeling a bit better?",
        336 => "You no longer shimmer!",
        338 => "Your aura fades!",
        339 => "Your firey aura fades!",
        340 => "Your icey aura fades!",
        341 => "Your aura fades!",
        346 => "Your stunned state wears off.",
        357 => "Your aura fades!",
        358 => "Your aura fades!",
        359 => "Your aura fades!",
        360 => "Your aura fades!",
        361 => "The fire within you extinguishes, and you a left feeling abit cold",
        362 => "The nasty odor vanishes, maybe a shower wouldn't be in the way right now",
        363 => "You return to your own pink color",
        364 => "Your coughing starts to dim and the acid vaporize in your mouth",
        365 => "You are no longer a living powerplant",
        _ => return Err(NoText(of)),
    })
}
