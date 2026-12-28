//! Who gets a line first, and what becomes of it.

use super::actor::{Actor, Refusal, Watched};
use super::line::{Line, Words, expand, loggable};
use super::table::{Command, CommandNumber};
use super::typing::Whose;
use super::{ALIAS_TOO_LONG, FROZEN, UNKNOWN, whole};
use crate::world::live::Aliases;

/// `afk`: whoever is away comes back with any command, and with this one does nothing else.
const AFK: CommandNumber = CommandNumber::of("afk");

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

/// Those whose programs hear a line together, one after the other. The first number that a program
/// of one of them returns decides for all: with 0 the line goes on to the next group, and anything
/// else takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Room,
    Monsters,
    Items,
}

impl Audience {
    /// In the order in which they hear it.
    pub const ALL: [Audience; 3] = [Audience::Room, Audience::Monsters, Audience::Items];

    fn holders(self) -> &'static [Holder] {
        match self {
            Audience::Room => &[Holder::Room],
            Audience::Monsters => &[Holder::Monsters],
            Audience::Items => &[Holder::Floor, Holder::Carried, Holder::Worn],
        }
    }
}

/// Whose special procedures do, in another order. The first that says so takes the line.
const SPECIALS: [Holder; 5] = [
    Holder::Room,
    Holder::Worn,
    Holder::Carried,
    Holder::Monsters,
    Holder::Floor,
];

/// Whoever gives the line, as far as those around them ask.
#[derive(Clone, Copy, Debug)]
pub struct Speaker {
    /// A player, also one in another shape: `IS_PC`. The others are monsters, which have no
    /// aliases, and whose commands no program hears.
    pub player: bool,
    /// They are in a room.
    pub somewhere: bool,
}

/// Who and what is around one character and may have programs that hear a line of theirs.
///
/// Nothing is asked for before it is needed: whoever hears the line can move the character, hurt
/// them or take things away, and the next question is then about what is so now.
pub trait Hearers {
    /// Somebody or something that may have programs or a special procedure.
    type Owner: Copy + PartialEq;

    /// One of the lists that they are in: the people of a room, what lies on its floor or is in
    /// somebody's hands. A room is alone in its own, and so is what somebody wears at one place.
    type List: Copy + PartialEq;

    /// A command heard on the way may itself have stopped play.
    fn interrupted(&self) -> bool {
        false
    }

    /// The character, or nothing if they are no longer in the world.
    fn speaker(&self) -> Option<Speaker>;

    /// The holder's lists where the character is now: one for each place where they can wear
    /// something, also where nothing is, and one of everything else.
    fn lists(&self, holder: Holder) -> Vec<Self::List>;

    /// Who is in it now, from the first to the last.
    fn members(&self, list: Self::List) -> Vec<Self::Owner>;

    /// Where that one is now, or nothing if it has left the world.
    fn list_of(&self, owner: Self::Owner) -> Option<Self::List>;

    /// Run those programs of `owner` that these words start ([`super::starts_at`]) up to the
    /// first that returns a number, and return that.
    fn program(&mut self, owner: Self::Owner, words: &Words) -> Option<i64>;
}

/// The world around one character, as far as a line of theirs concerns it.
pub trait Scene: Hearers {
    /// The character, or nothing if they are no longer in the world.
    fn actor(&self) -> Option<Actor>;

    /// Those of the player whose character it is.
    fn aliases(&self) -> Option<&Aliases>;

    /// Whether any compiled procedure was assigned when this world started.
    fn has_specials(&self) -> bool;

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
    whose: Whose,
}

impl<'a> Call<'a> {
    pub fn command(&self) -> Command {
        self.command
    }

    /// With the space before it: see [`Words::argument`].
    pub fn argument(&self) -> &'a [u8] {
        self.argument
    }

    /// Whose line it was, and whose a part of it still is that the command has the same body do.
    pub fn whose(&self) -> Whose {
        self.whose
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
/// monster's program did, which `whose` says: `command_interpreter`. What is longer than a line that
/// one can type is cut.
pub fn interpret<S: Scene>(scene: &mut S, line: &[u8], whose: Whose) -> Outcome {
    interpreted(scene, Line::of(line), whose, true)
}

/// `aliases`: whether the line may begin with one. The line that an alias stands for may not.
fn interpreted<S: Scene>(scene: &mut S, line: Line<'_>, whose: Whose, aliases: bool) -> Outcome {
    let Some(actor) = scene.actor() else {
        return Outcome::Gone;
    };
    let aliases = aliases && actor.connected && scene.speaker().is_some_and(|who| who.player);
    let kept = loggable(line, scene.aliases().filter(|_| aliases));
    scene.log(Log::Recent, &kept);

    if actor.frozen {
        scene.tell(FROZEN);
        return Outcome::Frozen;
    }
    let Some(words) = Words::of(line) else {
        return Outcome::Empty;
    };
    let own = scene.aliases().filter(|_| aliases);
    let meant = own.and_then(|own| own.line_for(&words.word));
    if let Some(line) = meant.map(|line| expand(line, words.argument)) {
        let Some(line) = line else {
            scene.tell(ALIAS_TOO_LONG);
            return Outcome::AliasTooLong;
        };
        return interpreted(scene, Line::of(&line), whose, false);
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
    if let Err(refusal) = actor.may_use(command.needs(), whose) {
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
        let kept = whole(&kept);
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
        whose,
    });
    Outcome::Ran(command)
}

/// Have programs hear a line. The holder whose program took it.
fn ask_programs<S: Hearers>(scene: &mut S, words: &Words) -> Option<Holder> {
    Audience::ALL
        .into_iter()
        .find_map(|audience| match answer(scene, audience, words) {
            Some((holder, taken)) if taken != 0 => Some(holder),
            _ => None,
        })
}

/// The first number that a program of these returns, as an `int`, which is what it becomes in
/// the C++ server, and whose it is. There, a -1 of an item is as good as nothing.
///
/// Everybody has a turn who is in the list when it begins and still there when it comes. If the
/// character leaves the world with a program, the line has been taken.
pub fn answer<S: Hearers>(
    scene: &mut S,
    audience: Audience,
    words: &Words,
) -> Option<(Holder, i32)> {
    let speaker = scene.speaker()?;
    if !speaker.player || !speaker.somewhere {
        return None;
    }
    for holder in audience.holders() {
        for list in scene.lists(*holder) {
            for owner in scene.members(list) {
                if scene.list_of(owner) != Some(list) {
                    continue;
                }
                let reply = scene.program(owner, words);
                let present = scene.speaker().is_some();
                if let Some(answer) = after_program(audience, reply, present, scene.interrupted()) {
                    return Some((*holder, answer));
                }
            }
        }
    }
    None
}

/// An interrupted line ends here, even when the program would have let it pass.
fn after_program(
    audience: Audience,
    reply: Option<i64>,
    present: bool,
    interrupted: bool,
) -> Option<i32> {
    if !present || interrupted {
        return Some(1);
    }
    let number = reply? as i32;
    (audience != Audience::Items || number != -1).then_some(number)
}

enum Hearing {
    Skip,
    Place,
    Ask,
}

/// Walking calls special itself. Only that call can still put a lost
/// character in room 3001 when the game started without procedures.
fn hearing(assigned: bool, somewhere: bool, number: CommandNumber) -> Hearing {
    match (assigned, somewhere) {
        (true, true) => Hearing::Ask,
        (true, false) => Hearing::Place,
        (false, false) if number.walks() => Hearing::Place,
        (false, _) => Hearing::Skip,
    }
}

/// Have the special procedures around a character hear a command, and say whose took it: what
/// `special` in `interpreter.c` does. Each step of a walk does it too, with the number of its
/// direction and no argument.
pub fn ask_specials<S: Scene>(
    scene: &mut S,
    number: CommandNumber,
    argument: &[u8],
) -> Option<Holder> {
    match hearing(scene.has_specials(), scene.speaker()?.somewhere, number) {
        Hearing::Skip => return None,
        Hearing::Place => {
            scene.place();
            return None;
        }
        Hearing::Ask => {}
    }
    for holder in SPECIALS {
        for list in scene.lists(holder) {
            let mut next = scene.members(list).first().copied();
            while let Some(owner) = next {
                if scene.special(owner, number, argument) || scene.interrupted() {
                    return Some(holder);
                }
                next = match holder {
                    Holder::Room | Holder::Worn => None,
                    _ => after(scene, owner),
                };
            }
        }
    }
    None
}

/// The next one after somebody where that one is now: if a special procedure has moved its owner,
/// the C++ server goes on with those in the other room.
fn after<S: Hearers>(scene: &S, owner: S::Owner) -> Option<S::Owner> {
    let members = scene.members(scene.list_of(owner)?);
    let mut behind = members.into_iter().skip_while(|one| *one != owner);
    behind.nth(1)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn who_hears_a_step_or_a_line() {
        let assigned = kani::any();
        let somewhere = kani::any();
        let number = CommandNumber(kani::any());
        let next = hearing(assigned, somewhere, number);
        let reply: Option<i64> = kani::any();
        let present: bool = kani::any();
        let interrupted: bool = kani::any();
        let holder: u8 = kani::any();
        let audience = match holder {
            0 => Audience::Room,
            1 => Audience::Monsters,
            _ => Audience::Items,
        };
        let observed = after_program(audience, reply, present, interrupted);
        if present && !interrupted {
            let passed = reply.map(|n| n as i32);
            let ignored = holder >= 2 && passed == Some(-1);
            assert_eq!(observed, if ignored { None } else { passed });
        } else {
            assert!(observed == Some(1));
        }
        kani::cover!(present && interrupted && reply == Some(0));
        kani::cover!(present && interrupted && holder >= 2 && reply == Some(-1));
        kani::cover!(observed.is_none() && reply.is_some());
        let called = assigned || number.0 <= 6;
        assert_eq!(matches!(next, Hearing::Ask), assigned && somewhere);
        assert_eq!(matches!(next, Hearing::Place), called && !somewhere);
        kani::cover!(matches!(next, Hearing::Ask) && number.0 == 15, "look");
        kani::cover!(
            matches!(next, Hearing::Skip) && !somewhere,
            "nobody hears it"
        );
        kani::cover!(
            !assigned && matches!(next, Hearing::Place) && number.0 == 6,
            "down"
        );
    }
}
