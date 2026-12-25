//! What the C++ server does and this one does not yet. Whoever comes to such a place in the game says
//! so here, so the list of what is missing comes from the program.

use std::collections::BTreeMap;
use std::fmt;

use game::commands::{Command, Handler};
use game::skills::Skill;
use game::spells::working::doing;

macro_rules! parts {
    ($($part:ident $what:literal,)*) => {
        /// A part of the game that is not a command.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Part { $($part),* }

        impl Part {
            pub const ALL: &[Part] = &[$(Part::$part),*];

            fn what(self) -> &'static str {
                match self { $(Part::$part => $what),* }
            }
        }
    };
}

parts! {
    Arena "whoever comes in reads that the arena is open",
    Auction "the auction goes on",
    AuctionEnds "whoever loses their link leaves the auction",
    Banished "players without a link go to the void when their zone is swept",
    Casino "the bank of the casino earns",
    Charges "monks take what is left of the power of a spell",
    Charging "whoever charges somebody rushes there",
    CharmHolds "a throw to break a charm",
    CommandPrograms "programs that hear a command",
    CopiesOfCorpses "the corpse of a player outlives a crash",
    CrashSaves "everybody is saved in a crash",
    DeathTraps "a room that kills whoever comes in",
    Disasters "a disaster strikes",
    DrainedLife "poison drains life",
    EffectsEnd "what a spell or a skill has begun ends by itself",
    Gmcp "the map and the health of the client (GMCP)",
    GodsLog "gods read what the log says, and it says who logs in and which newcomer waits for `auth`",
    GodsSaves "`gods.d` gets a copy of each save of a god",
    GreetingPrograms "programs that greet, or run as somebody comes in",
    Hangs "a server that hangs ends itself",
    Holding "somebody holds another one, who struggles to get free",
    Idling "players who type nothing are taken to the void, lose experience, and write no more on a board",
    ItemPrograms "programs of items that run by chance",
    Letters "the letters of a deleted player go with them",
    ListOfKillings "the file of who has killed whom",
    Lists "the lists of heroes and gods, and what each player owns for `eqlist.d`",
    Looting "killers who take by themselves what is in a corpse",
    Mail "the post tells what waits",
    Messages "gods read what others have left for them",
    MonsterPrograms "programs of monsters that run by chance or for what they saw",
    Pirates "the pirates land and leave",
    Plants "plants grow",
    PoisonedBlows "a blow that poisons",
    RentOfCorpses "what a corpse in the morgue costs",
    Riding "whether a rider stays on their mount",
    RoomPrograms "programs of rooms that run by chance",
    ShutdownRequest "SIGUSR2 ends the game after everybody is saved",
    SpecialProcedures "special procedures, but for those of boards and banks",
    SpellsOfWeapons "a spell that a weapon lets out",
    Traps "traps",
    Vote "the vote goes on",
    Wear "what somebody wears suffers from blows, and breaks",
    WeatherPrograms "programs that wait for an hour of the day",
    Webs "a throw to get out of a web",
    Whod "a second port says who plays (WHOD)",
    WritingOnThings "writing on paper",
    ZonePrograms "programs of zones for whoever dies there",
}

/// Something that is not ported yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Missing {
    /// All commands that this one serves.
    Commands(Handler),
    /// All spells that nothing does yet: [`NotHere`](game::spells::working::NotHere).
    Spells,
    Part(Part),
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::Commands(handler) => {
                let served = Command::all().filter(|command| command.handler() == *handler);
                let names: Vec<&str> = served.map(Command::name).collect();
                write!(f, "command {}", names.join(", "))
            }
            Missing::Spells => {
                let names: Vec<&str> = spells().map(|spell| spell.terms().name).collect();
                write!(f, "spells {}", names.join(", "))
            }
            Missing::Part(part) => write!(f, "{}", part.what()),
        }
    }
}

/// All that can be cast, and do nothing yet.
fn spells() -> impl Iterator<Item = Skill> {
    let all = Skill::ALL
        .iter()
        .copied()
        .filter(|spell| spell.terms().is_cast);
    all.filter(|spell| doing(*spell).is_none())
}

/// How often the game came to each since the server started.
#[derive(Clone, Debug, Default)]
pub struct Asked(BTreeMap<Missing, u64>);

impl Asked {
    pub fn asks(&mut self, what: Missing) {
        *self.0.entry(what).or_default() += 1;
    }

    pub fn iter(&self) -> impl Iterator<Item = (Missing, u64)> {
        self.0.iter().map(|(what, count)| (*what, *count))
    }
}

/// All of them.
pub fn all() -> impl Iterator<Item = Missing> {
    let mut handlers: Vec<Handler> = Command::all().map(Command::handler).collect();
    handlers.sort();
    handlers.dedup();
    let handlers = handlers.into_iter();
    let commands = handlers.filter(|handler| crate::handlers::doing(*handler).is_none());
    let commands = commands.map(Missing::Commands);
    let spells = spells().next().map(|_| Missing::Spells);
    let parts = Part::ALL.iter().copied().map(Missing::Part);
    commands.chain(spells).chain(parts)
}
