//! What a pool and a cocoon are for those who are in one, and for those who look at one: `liquid_proc` and
//! `cocoon_proc` in spec_mobs.c.

use crate::calendar::Clock;
use crate::commands::{CommandNumber, first_that_counts};
use crate::find::{self, People, Wanted};
use crate::recovery;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::CharacterId;

/// How much a cocoon heals each time, in percent of what an hour gives. Whoever changes it changes
/// `COCOON_HEALS` of the C++ server, too: compat/0352-a-cocoon-heals.patch.
const HEALS: u32 = 100;

/// A shape in which nobody can do much.
#[derive(Clone, Copy, Debug)]
pub struct Still {
    /// What whoever is in it can do. The game goes on with that, and others notice it.
    can: &'static [CommandNumber],
    is_noticed: &'static str,
    /// What they read who try anything else.
    cannot: &'static str,
    /// What somebody reads who looks at it, and what the others and whoever is in it read of that.
    is_seen: [&'static str; 3],
}

/// The commands by their names.
mod names {
    use crate::commands::CommandNumber;

    macro_rules! commands {
        ($($name:ident $word:literal,)*) => {
            $(pub const $name: CommandNumber = CommandNumber::of($word);)*
        };
    }

    commands! {
        NORTH "north", EAST "east", SOUTH "south", WEST "west", UP "up", DOWN "down",
        ENTER "enter", EXITS "exits", LOOK "look", EXAMINE "examine", SCORE "score", HELP "help",
        WHO "who", ECHO "echo", STAND "stand", SIT "sit", NEWS "news", WEATHER "weather",
        SAVE "save", TIME "time", INFO "info", LEVELS "levels", BRIEF "brief", WIZLIST "wizlist",
        CONSIDER "consider", RETURN "return", CREDITS "credits", COMPACT "compact",
        DEAFEN "deafen", WHOZONE "whozone", ATTRIBUTE "attribute", WORLD "world",
        ALLSPELLS "allspells", LEECHES "leeches", SPELLS "spells", COMMANDS "commands",
        DISPLAY "display", COLOR "color", NOTELL "notell", FLAGS "flags", AUTOEXIT "autoexit",
        HELPTOPICS "helptopics", MOTD "motd", PAGE "page", CHANNELS "channels",
    }
}

impl Still {
    pub const POOL: Still = Still {
        can: &{
            use names::*;
            [
                NORTH, EAST, SOUTH, WEST, UP, DOWN, ENTER, EXITS, SCORE, HELP, WHO, STAND, SIT,
                NEWS, WEATHER, SAVE, TIME, INFO, LEVELS, BRIEF, WIZLIST, CONSIDER, CREDITS,
                COMPACT, DEAFEN, ATTRIBUTE, WORLD, ALLSPELLS, SPELLS, COMMANDS, DISPLAY, COLOR,
                NOTELL, FLAGS, AUTOEXIT, HELPTOPICS, MOTD, PAGE, CHANNELS, WHOZONE, ECHO, RETURN,
                LOOK, LEECHES,
            ]
        },
        is_noticed: "You notice some strange motions in $n...",
        cannot: "You can't do much of anything in this form.\n\r",
        is_seen: [
            "The pool seems almost alive as the murky liquid swirls about.\n\r",
            "$n looks curiously at $N.",
            "$n looks curiously at you.",
        ],
    };

    /// Nobody goes anywhere in it, or sees what is around.
    pub const COCOON: Still = Still {
        can: &{
            use names::*;
            [
                RETURN, SCORE, HELP, WHO, NEWS, SAVE, TIME, INFO, LEVELS, WIZLIST, CREDITS, DEAFEN,
                ATTRIBUTE, WORLD, ALLSPELLS, SPELLS, COMMANDS, COLOR, NOTELL, FLAGS, HELPTOPICS,
                MOTD, PAGE, CHANNELS, WHOZONE, ECHO,
            ]
        },
        is_noticed: "You notice some movement from within $n...",
        cannot: "You can't do much in this regenerative state.\n\r",
        is_seen: [
            "The cocoon pulsates slowly, and you notice movement through its opaque skin.\n\r",
            "$n examines $N.",
            "$n examines you closely.",
        ],
    };

    /// Somebody has typed a command where this one is, and maybe in it, and this behind it. Whether nothing
    /// else comes of that.
    pub fn hears(
        &self,
        scene: &mut impl Stage,
        it: CharacterId,
        who: CharacterId,
        command: CommandNumber,
        argument: &[u8],
    ) -> bool {
        if who == it {
            let can = self.can.contains(&command);
            match can {
                true => scene.act(&Act::new(self.is_noticed, it).hidden(), To::Room),
                false => scene.tell(it, self.cannot),
            }
            return !can;
        }
        let looks = [names::LOOK, names::EXAMINE].contains(&command);
        let (name, _) = first_that_counts(argument);
        let is_seen = looks
            && !name.is_empty()
            && find::person(scene, who, Wanted::read(&name), People::Here) == Some(it);
        if is_seen {
            let [own, others, it_reads] = self.is_seen;
            let act = |text| Act::new(text, who).towards(it).hidden();
            scene.tell(who, own);
            scene.act(&act(others), To::Room);
            scene.act(&act(it_reads), To::Other);
        }
        is_seen
    }
}

/// A cocoon has its turn, and heals whoever is in it.
pub fn regenerates(scene: &mut (impl Stage + Clock), cocoon: CharacterId) {
    recovery::heals(scene, cocoon, HEALS);
    scene.tell(cocoon, "You regenerate...\n\r");
}
