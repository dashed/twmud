//! Who gets a line first, and what becomes of it.

use super::actor::{Actor, Refusal, Watched};
use super::line::{Alias, Line, Words, loggable, without_space};
use super::table::{Command, CommandNumber};
use super::{ALIAS_TOO_LONG, FROZEN, UNKNOWN};

/// `afk`: whoever is away comes back with any command, and with this one does nothing else.
const AFK: CommandNumber = CommandNumber(420);

/// Commands that do not betray whoever hides, by number (`hide_test` in `interpreter.c`): those
/// that look at something, change a setting, or speak to somebody elsewhere, and `hide` itself.
const QUIET: [u16; 47] = [
    8, 15, 16, 19, 20, 38, 39, 54, 55, 62, 69, 76, 168, 174, 199, 200, 201, 212, 213, 215, 217,
    233, 236, 237, 238, 259, 320, 323, 324, 325, 337, 338, 341, 347, 348, 350, 351, 400, 404, 417,
    234, 153, 41, 253, 556, 557, 558,
];

/// Where those are who may take a line before its command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Holder {
    /// The room itself.
    Room,
    /// The monsters in it.
    Monsters,
    /// The items on its floor.
    Floor,
    /// The items that the character carries.
    Carried,
    /// The items that they wear, from the first place to the last.
    Worn,
}

/// Whose programs hear a line, in this order. Within a group, the first number that a program
/// returns decides: 0 lets the line go on to the next group, and anything else takes it.
const PROGRAMS: [&[Holder]; 3] = [
    &[Holder::Room],
    &[Holder::Monsters],
    &[Holder::Floor, Holder::Carried, Holder::Worn],
];

/// Whose special procedures do, in another order. The first that says so takes the line.
const SPECIALS: [Holder; 5] = [
    Holder::Room,
    Holder::Worn,
    Holder::Carried,
    Holder::Monsters,
    Holder::Floor,
];

/// The world around one character, as far as a line of theirs concerns it.
///
/// Nothing is asked for before it is needed: whoever hears the line can move the character, hurt
/// them or take things away, and the next question is then about what is so now.
pub trait Scene {
    /// Somebody or something that may have programs or a special procedure.
    type Owner: Copy;

    /// The character, or nothing if they are no longer in the world.
    fn actor(&self) -> Option<Actor>;

    /// Those that the character has, in the order of their places.
    fn aliases(&self) -> &[Alias];

    /// What any line ends, before it is looked at: somebody whose mount is in another room is no
    /// longer on it and stands, a board that they were writing on is saved and free again, and a
    /// file that a god was editing is closed.
    fn begin(&mut self);

    /// The first of the holder's where the character is now, or the next one after somebody, in
    /// the room or the hands where that one is: a round goes on where it began, also when a
    /// program has moved the character meanwhile.
    fn next(&self, holder: Holder, after: Option<Self::Owner>) -> Option<Self::Owner>;

    /// Run those programs of `owner` that these words start ([`super::starts_at`]) up to the
    /// first that returns a number, and return that.
    fn program(&mut self, owner: Self::Owner, words: &Words) -> Option<i64>;

    /// Call the special procedure of `owner`, if there is one. Whether it takes the line.
    fn special(&mut self, owner: Self::Owner, number: CommandNumber, argument: &[u8]) -> bool;

    /// Put a character who is in no room into room 3001.
    fn place(&mut self);

    /// The character is back at the keyboard, which they and the room are told.
    fn come_back(&mut self);

    /// The character no longer hides, which they and the room are told ([`super::BETRAYED`]).
    fn betray(&mut self);

    /// Say this to the character, if anybody is connected to them.
    fn tell(&mut self, text: &'static str);

    /// Keep a line that has nothing secret in it.
    fn log(&mut self, log: Log, line: &[u8]);

    /// Do what the command does.
    fn run(&mut self, call: Call);
}

/// A command that is to be done now, with what was typed after it. Only [`interpret`] makes one,
/// when nobody has taken the line and the character may use the command, also in the position that
/// they are in. It is for one use.
#[derive(Debug)]
pub struct Call<'a> {
    command: Command,
    argument: &'a [u8],
}

impl<'a> Call<'a> {
    pub fn command(&self) -> Command {
        self.command
    }

    /// With the space before it: see [`Words::argument`].
    pub fn argument(&self) -> &'a [u8] {
        self.argument
    }
}

/// Where a line is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Log {
    /// With the last few of everybody, for the report of a crash. Every line comes here, and
    /// with an alias also the line that it stands for.
    Recent,
    /// In the server's log, because a god asked for it.
    OfAGodsChoice,
    /// In the server's log, because the character is a god.
    OfAGod,
}

impl Log {
    /// What is written: `name` is what others see of the character for [`Log::Recent`], and
    /// otherwise the name of whoever is behind them.
    pub fn entry(self, name: &[u8], line: &[u8]) -> Vec<u8> {
        let (between, after, longest) = match self {
            Log::Recent => (": ", "\n", 255),
            Log::OfAGodsChoice => (":", " (logall)", 199),
            Log::OfAGod => (":", " (std log)", 199),
        };
        let mut entry = [name, between.as_bytes(), line, after.as_bytes()].concat();
        entry.truncate(longest);
        entry
    }
}

/// Who took a line, so that no handler ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taker {
    Program(Holder),
    Special(Holder),
}

/// What became of a line. The C++ server does not tell its callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Frozen,
    /// Nothing was typed but space.
    Empty,
    AliasTooLong,
    Taken(Taker),
    /// No command begins with the word.
    Unknown,
    /// `afk` from somebody who was away.
    CameBack,
    Refused(Command, Refusal),
    Ran(Command),
    /// The character is gone from the world, before the line got to a command.
    Gone,
}

/// Do what a line says, whether a player typed it, somebody forced it on the character, or a
/// monster's program did: `command_interpreter`. What is longer than a line that one can type is cut.
pub fn interpret<S: Scene>(scene: &mut S, line: &[u8]) -> Outcome {
    interpreted(scene, Line::of(line), true)
}

/// `aliases`: whether the line may begin with one. The line that an alias stands for may not.
fn interpreted<S: Scene>(scene: &mut S, line: Line<'_>, aliases: bool) -> Outcome {
    let Some(actor) = scene.actor() else {
        return Outcome::Gone;
    };
    let aliases = aliases && actor.connected && actor.player;
    let kept = loggable(line, if aliases { scene.aliases() } else { &[] });
    scene.log(Log::Recent, &kept);

    scene.begin();
    if actor.frozen {
        scene.tell(FROZEN);
        return Outcome::Frozen;
    }
    let Some(words) = Words::of(line) else {
        return Outcome::Empty;
    };
    if aliases && let Some(alias) = Alias::find(scene.aliases(), &words.word) {
        let Some(line) = alias.expand(words.argument) else {
            scene.tell(ALIAS_TOO_LONG);
            return Outcome::AliasTooLong;
        };
        return interpreted(scene, Line::of(&line), false);
    }

    if let Some(holder) = ask_programs(scene, &words) {
        return Outcome::Taken(Taker::Program(holder));
    }
    let Some(command) = Command::find(&words.word) else {
        scene.tell(UNKNOWN);
        return Outcome::Unknown;
    };
    // Any command, also one that is then refused.
    if scene.actor().is_some_and(|actor| actor.away) {
        scene.come_back();
        if command.number() == AFK {
            return Outcome::CameBack;
        }
    }
    let Some(actor) = scene.actor() else {
        return Outcome::Gone;
    };
    if let Err(refusal) = actor.may_use(command.needs()) {
        scene.tell(refusal.text());
        return Outcome::Refused(command, refusal);
    }
    // Walking asks them itself, for each step.
    if !command.number().walks() {
        if let Some(holder) = ask_specials(scene, command.number(), words.argument) {
            return Outcome::Taken(Taker::Special(holder));
        }
        // Whoever let the line pass may have changed what the character may do. As in the C++
        // server, that is not looked at again: they have begun.
        let Some(actor) = scene.actor() else {
            return Outcome::Gone;
        };
        let kept = without_space(&kept);
        match actor.watched {
            Watched::No => {}
            Watched::ByAGod => scene.log(Log::OfAGodsChoice, kept),
            Watched::AsAGod => scene.log(Log::OfAGod, kept),
        }
    }
    if scene.actor().is_some_and(|actor| actor.hidden) && !QUIET.contains(&command.number().0) {
        scene.betray();
    }
    scene.run(Call {
        command,
        argument: words.argument,
    });
    Outcome::Ran(command)
}

/// Have programs hear a line. The holder whose program took it.
fn ask_programs<S: Scene>(scene: &mut S, words: &Words) -> Option<Holder> {
    for group in PROGRAMS {
        let actor = scene.actor()?;
        if !actor.player || !actor.somewhere {
            continue;
        }
        let answer = group
            .iter()
            .find_map(|holder| Some((*holder, answer(scene, *holder, words)?)));
        match answer {
            Some((holder, taken)) if taken != 0 => return Some(holder),
            _ => {}
        }
    }
    None
}

/// The first number that a program of these returns, as an `int`, which is what it becomes in
/// the C++ server. There, a -1 of an item is as good as nothing.
fn answer<S: Scene>(scene: &mut S, holder: Holder, words: &Words) -> Option<i32> {
    let item = matches!(holder, Holder::Floor | Holder::Carried | Holder::Worn);
    let mut next = scene.next(holder, None);
    while let Some(owner) = next {
        let answer = scene.program(owner, words).map(|number| number as i32);
        if answer.is_some_and(|number| !(item && number == -1)) {
            return answer;
        }
        next = scene.next(holder, Some(owner));
    }
    None
}

/// Have the special procedures around a character hear a command, and say whose took it: what
/// `special` in `interpreter.c` does. Each step of a walk does it too, with the number of its
/// direction and no argument.
pub fn ask_specials<S: Scene>(
    scene: &mut S,
    number: CommandNumber,
    argument: &[u8],
) -> Option<Holder> {
    if !scene.actor()?.somewhere {
        scene.place();
        return None;
    }
    for holder in SPECIALS {
        let mut next = scene.next(holder, None);
        while let Some(owner) = next {
            if scene.special(owner, number, argument) {
                return Some(holder);
            }
            next = scene.next(holder, Some(owner));
        }
    }
    None
}
