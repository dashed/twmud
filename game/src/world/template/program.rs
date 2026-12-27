//! The programs that builders wrote for monsters, items, rooms and zones, as text. What they
//! mean is not looked at here.
//!
//! There are two kinds. The older one is for monsters only, in `mobprogs/` (`boot_mprog` in
//! mobprog.c), and has a few lines of commands for each trigger. The newer one, in `progs/`
//! (`GetMPFunctions` in mobprog2.c), has functions, and some of these are called by a trigger.

use std::collections::BTreeMap;

use super::super::number::{ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use super::super::text::Text;
use super::reader::{Findings, LIST_LINE, PROGRAM_LINE, Reader, is_space, number, without_space};
use super::report::{LoadError, Oddity, Place, Problem, Reference, Target};
use super::{Definitions, Files};

/// What has a program, and which.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Programs {
    /// The older ones, in the order of the server's list: the last in the file
    /// is the first here.
    pub old: BTreeMap<MonsterNumber, Vec<OldProgram>>,
    pub monsters: BTreeMap<MonsterNumber, Script>,
    pub items: BTreeMap<ItemNumber, Script>,
    pub rooms: BTreeMap<RoomNumber, Script>,
    pub zones: BTreeMap<ZoneNumber, Script>,
}

/// Commands that a monster gives when something happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldProgram {
    pub trigger: Trigger,
    /// What must be said, done or given, or how probable it is. The space in front of it in the
    /// file is part of it.
    pub argument: Text,
    /// Lines, each with its end.
    pub commands: Text,
    /// The line with the trigger. Those of the commands follow it.
    pub at: Place,
}

macro_rules! triggers {
    ($($trigger:ident $name:literal,)*) => {
        /// What starts an [`OldProgram`].
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Trigger { $($trigger),* }

        impl Trigger {
            const ALL: &[(Trigger, &str)] = &[$((Trigger::$trigger, $name)),*];
        }
    };
}
triggers! {
    Act "act_prog",
    Speech "speech_prog",
    Rand "rand_prog",
    Fight "fight_prog",
    Death "death_prog",
    Health "health_prog",
    Entry "entry_prog",
    Greet "greet_prog",
    AllGreet "all_greet_prog",
    Give "give_prog",
    Bribe "bribe_prog",
    Spell "spell_prog",
    Weather "weather_prog",
}

impl Trigger {
    /// The word for it in the files.
    pub fn name(self) -> &'static str {
        Trigger::ALL[self as usize].1
    }

    pub fn named(word: &[u8]) -> Option<Trigger> {
        let named = |(_, name): &&(Trigger, &str)| name.as_bytes().eq_ignore_ascii_case(word);
        Trigger::ALL.iter().find(named).map(|(trigger, _)| *trigger)
    }
}

/// What the files of the newer kind define for one monster, item, room or zone. A file that
/// another one includes is part of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    /// In the order of the server's list: the last in the file is the first here.
    pub functions: Vec<Function>,
    /// In the order of the file.
    pub constants: Vec<Constant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: Text,
    /// What is between its parentheses.
    pub parameters: Text,
    /// What is between its braces.
    pub code: Text,
    /// The line with its name.
    pub at: Place,
    /// The number of the line on which the code begins.
    pub code_line: usize,
}

/// `#define`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant {
    pub name: Text,
    pub expression: Text,
    pub at: Place,
}

/// A line with a `#` as the server takes it: spaces at its end do not count, but a tab does, and
/// so do spaces if the file ends there and not with a new line. A file is then looked for with them
/// in its name.
fn without_blanks(mut line: &[u8], is_ended: bool) -> &[u8] {
    while is_ended && let [rest @ .., b' '] = line {
        line = rest;
    }
    line
}

/// Names that a script may use for more than one function, because a trigger calls them.
const TRIGGERS: [&str; 16] = [
    "rand_prog",
    "all_greet_prog",
    "greet_prog",
    "give_prog",
    "weather_prog",
    "speech_prog",
    "death_prog",
    "fight_prog",
    "entry_prog",
    "kill_prog",
    "command_prog",
    "wear_prog",
    "remove_prog",
    "get_prog",
    "drop_prog",
    "arena_prog",
];

impl Function {
    /// Whether something that happens in the game calls it.
    pub fn is_trigger(&self) -> bool {
        is_trigger(self.name.as_bytes())
    }

    /// Each of its [`parameters`].
    pub fn each_parameter(&self) -> impl Iterator<Item = &[u8]> {
        parameters(self.parameters.as_bytes())
    }
}

/// What is between the commas, without the space in front. Nothing is behind the last comma.
pub fn parameters(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = text;
    std::iter::from_fn(move || {
        rest = without_space(rest);
        if rest.is_empty() {
            return None;
        }
        let comma = rest.iter().position(|byte| *byte == b',');
        let (parameter, after) = rest.split_at(comma.unwrap_or(rest.len()));
        rest = after.get(1..).unwrap_or_default();
        Some(parameter)
    })
}

fn is_trigger(name: &[u8]) -> bool {
    let mut triggers = TRIGGERS.iter();
    triggers.any(|trigger| trigger.as_bytes().eq_ignore_ascii_case(name))
}

pub(super) fn load<'a>(
    files: &'a Files,
    world: &Definitions,
    findings: &mut Findings<'a>,
) -> Result<Programs, LoadError> {
    let mut programs = Programs {
        old: old_programs(files, world, findings)?,
        ..Programs::default()
    };
    let monster = |number: i64| {
        let number = MonsterNumber(number as i32);
        let known = world.monsters.find(number).is_some();
        known.then_some(number).ok_or(Target::Monster(number))
    };
    let item = |number: i64| {
        let number = ItemNumber(number as i32);
        let known = world.items.find(number).is_some();
        known.then_some(number).ok_or(Target::Item(number))
    };
    let room = |number: i64| {
        let number = RoomNumber(number);
        let known = world.rooms.contains_key(&number);
        known.then_some(number).ok_or(Target::Room(number))
    };
    // The one with this room, unless it is the last room of its zone: that gives the next one.
    let zone = |number: i64| {
        let number = RoomNumber(number);
        let zone = world.zones.iter().position(|zone| zone.last_room > number);
        zone.map(|zone| ZoneNumber(zone as u16))
            .ok_or(Target::ZoneOf(number))
    };
    programs.monsters = scripts(files, "mob", monster, findings)?;
    programs.items = scripts(files, "obj", item, findings)?;
    programs.zones = scripts(files, "zone", zone, findings)?;
    programs.rooms = scripts(files, "room", room, findings)?;
    Ok(programs)
}

// ---- The older kind ----

const OLD_LIST: &str = "mobprogs/mobprog.ini";

fn old_programs<'a>(
    files: &'a Files,
    world: &Definitions,
    findings: &mut Findings<'a>,
) -> Result<BTreeMap<MonsterNumber, Vec<OldProgram>>, LoadError> {
    let mut list = Reader::open(files, OLD_LIST, findings)?;
    let mut entries = Vec::new();
    loop {
        // At the end of the file, the server does not notice that it read nothing, and takes
        // what it read before.
        if list.scan_ends() {
            let last = entries.last().cloned();
            let Some(last) = last else {
                return Err(list.error(Problem::Expected("a monster and its program")));
            };
            list.note(Oddity::LastEntryTwice);
            entries.push(last);
            break;
        }
        let number = MonsterNumber(list.scan("the monster with a program")?);
        let Some(name) = list.scan_word() else {
            return Err(list.error(Problem::EndsIn("the list of programs")));
        };
        let known = world.monsters.find(number).is_some();
        if !known {
            list.dangling(Reference::Program, Target::Monster(number));
        }
        let name = format!("mobprogs/{}.prg", String::from_utf8_lossy(name));
        if known && files.get(&name).is_none() {
            list.note(Oddity::NoProgram(name.clone()));
        }
        entries.push((number, name, known));
        if list.at_end() {
            break;
        }
    }
    let mut programs = BTreeMap::<_, Vec<OldProgram>>::new();
    for (number, name, known) in entries {
        if !known || files.get(&name).is_none() {
            continue;
        }
        let mut file = Reader::open(files, &name, findings)?;
        while let Some(program) = old_program(&mut file) {
            programs.entry(number).or_default().insert(0, program);
        }
    }
    Ok(programs)
}

/// The next program, up to a line that begins with a `~`: `read_mobprog`. None at the end, or
/// where the server stops because the file does, or because it cannot read what comes.
fn old_program(file: &mut Reader) -> Option<OldProgram> {
    // MAX_STRING_LENGTH, less a zero.
    const MOST: usize = 4095;
    let ends = |file: &mut Reader, why| {
        file.note(Oddity::ProgramBreaksOff(why));
        None
    };
    // Whatever stands behind the @ is a comment.
    let mut head = match file.next_line(PROGRAM_LINE)? {
        [b'@', ..] => return None,
        [b'>', head @ ..] => without_space(head),
        _ => return ends(file, "a program begins with a >, and a @ ends the file"),
    };
    // The name may be in a later line, and in quotes.
    while head.is_empty() {
        let Some(line) = file.next_line(PROGRAM_LINE) else {
            return ends(file, "it has no trigger");
        };
        head = without_space(line);
    }
    let at = file.place();
    let (word, argument) = match head {
        [quote @ (b'\'' | b'"'), head @ ..] => {
            let end = head.iter().position(|byte| byte == quote);
            end.map_or((head, &[][..]), |end| (&head[..end], &head[end + 1..]))
        }
        _ => {
            let end = head.iter().position(|byte| is_space(*byte));
            head.split_at(end.unwrap_or(head.len()))
        }
    };
    let Some(trigger) = Trigger::named(word) else {
        return ends(file, "there is no such trigger");
    };
    let end = argument
        .iter()
        .position(|byte| matches!(byte, b'\n' | b'\r'));
    let argument = Text::from(&argument[..end.unwrap_or(argument.len())]);
    if file.at_end() {
        return ends(file, "it has no commands");
    }

    let mut commands = Vec::new();
    loop {
        let Some(line) = file.next_line(PROGRAM_LINE) else {
            return ends(file, "no ~ ends it");
        };
        if line[0] == b'~' {
            break;
        }
        if commands.len() + line.len() > MOST {
            return ends(file, "it has more than 4,095 bytes");
        }
        commands.extend_from_slice(line);
        if file.at_end() && line.last() != Some(&b'\n') {
            break;
        }
    }
    Some(OldProgram {
        trigger,
        argument,
        commands: file.read(commands),
        at,
    })
}

// ---- The newer kind ----

/// Reads a list of numbers and the names of their programs, and the programs. `target` finds
/// what a number of the list is.
fn scripts<'a, N: Copy + Ord>(
    files: &'a Files,
    kind: &str,
    target: impl Fn(i64) -> Result<N, Target>,
    findings: &mut Findings<'a>,
) -> Result<BTreeMap<N, Script>, LoadError> {
    let mut scripts = BTreeMap::<N, Script>::new();
    let directory = format!("progs/{kind}progs");
    let list = format!("progs/{kind}prog.ini");
    let mut list = Reader::open(files, &list, findings)?;
    let mut entries = Vec::new();
    while let Some(line) = list.next_line(LIST_LINE) {
        let word = number(line).map(|(number, rest)| (number, without_space(rest)));
        let Some((number, word @ [_, ..])) = word else {
            list.skipped(line);
            continue;
        };
        let end = word.iter().position(|byte| is_space(*byte));
        let word = String::from_utf8_lossy(&word[..end.unwrap_or(word.len())]);
        let Some(name) = file_name(&directory, &word).filter(|name| files.get(name).is_some())
        else {
            list.note(Oddity::NoProgram(format!("{directory}/{word}.prg")));
            continue;
        };
        match target(number) {
            Ok(target) => entries.push((target, name)),
            Err(target) => list.dangling(Reference::Program, target),
        }
    }
    for (target, name) in entries {
        let mut splitter = Splitter {
            files,
            directory: &directory,
            open: Vec::new(),
            script: scripts.entry(target).or_default(),
        };
        splitter.file(name, findings)?;
    }
    Ok(scripts)
}

/// The program `word` in a directory. It may be in another one, such as `../include/string`. The
/// server opens the name as it is; here it is brought to the form that [`Files`] have.
fn file_name(directory: &str, word: &str) -> Option<String> {
    let mut path: Vec<&str> = directory.split('/').collect();
    for part in word.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            part => path.push(part),
        }
    }
    Some(format!("{}.prg", path.join("/")))
}

/// So many files can be open, each because the one before includes it: patch 0233.
const MOST_INCLUDES: usize = 10;

/// Splits the text of programs into functions.
struct Splitter<'a, 's> {
    files: &'a Files,
    directory: &'s str,
    /// The files that are being read, each because the one before includes it.
    open: Vec<String>,
    script: &'s mut Script,
}

impl<'a> Splitter<'a, '_> {
    fn file(&mut self, name: String, findings: &mut Findings<'a>) -> Result<(), LoadError> {
        let mut file = Reader::open(self.files, &name, findings)?;
        self.open.push(name);
        let text = file.all();
        let mut at = 0;
        // Whatever is between functions is skipped, but not a > or a # in it.
        while let Some(next) = find(text, at, |byte| matches!(byte, b'>' | b'#')) {
            at = next + 1;
            file.go_to(next);
            let went_on = if text[next] == b'#' {
                self.directive(text, at, &mut file)?
            } else {
                match function(text, at, file.place()) {
                    Err(why) => Err(why),
                    Ok((function, _)) if self.is_taken(&function) => {
                        Err("a function has the name of another one")
                    }
                    Ok((function, end)) => {
                        self.script.functions.insert(0, function);
                        Ok(end)
                    }
                }
            };
            match went_on {
                Ok(end) => at = end,
                Err(why) => {
                    file.note(Oddity::ProgramBreaksOff(why));
                    break;
                }
            }
        }
        self.open.pop();
        Ok(())
    }

    fn is_taken(&self, function: &Function) -> bool {
        let same = |other: &Function| {
            let name = function.name.as_bytes();
            other.name.as_bytes().eq_ignore_ascii_case(name)
        };
        !function.is_trigger() && self.script.functions.iter().any(same)
    }

    /// `#include` and `#define`, up to the end of the line. Gives where to go on.
    #[allow(clippy::type_complexity)]
    fn directive(
        &mut self,
        text: &'a [u8],
        start: usize,
        file: &mut Reader<'a, '_>,
    ) -> Result<Result<usize, &'static str>, LoadError> {
        let end = find(text, start, |byte| matches!(byte, b'\n' | b'\r')).unwrap_or(text.len());
        let line = without_blanks(&text[start..end], end < text.len());
        if line.len() > LONGEST_DIRECTIVE {
            file.note(Oddity::DirectiveLeftOut("it is too long"));
            return Ok(Ok(end));
        }
        let (command, rest) = word(line);
        let rest = without_space(rest);
        if command.eq_ignore_ascii_case(b"include") {
            if rest.len() > LONGEST_NAME {
                let why = "the name of its file is too long";
                file.note(Oddity::DirectiveLeftOut(why));
                return Ok(Ok(end));
            }
            let included = String::from_utf8_lossy(rest);
            let name = file_name(self.directory, &included);
            match name.filter(|name| self.files.get(name).is_some()) {
                Some(name) if self.open.contains(&name) => {
                    file.note(Oddity::DirectiveLeftOut("the file includes itself"));
                }
                Some(_) if self.open.len() == MOST_INCLUDES => {
                    let why = "more than 10 files include each other";
                    file.note(Oddity::DirectiveLeftOut(why));
                }
                Some(name) => self.file(name, file.findings)?,
                None => {
                    let name = format!("{}/{included}.prg", self.directory);
                    file.note(Oddity::NoProgram(name));
                }
            }
        } else if command.eq_ignore_ascii_case(b"define") {
            let (name, expression) = word(rest);
            if name.len() > LONGEST_NAME {
                let why = "the name of its constant is too long";
                file.note(Oddity::DirectiveLeftOut(why));
                return Ok(Ok(end));
            }
            // EvalValue returns before GetVarList for an empty expression.
            // It neither introduces a name nor replaces an earlier value.
            let expression = without_space(expression).trim_ascii_end();
            if expression.is_empty() {
                return Ok(Ok(end));
            }
            let constant = Constant {
                name: name.into(),
                expression: expression.into(),
                at: file.place(),
            };
            let mut constants = self.script.constants.iter_mut();
            match constants.find(|other| other.name == constant.name) {
                Some(other) => *other = constant,
                None => self.script.constants.push(constant),
            }
        } else {
            file.skipped(&text[start - 1..end]);
        }
        Ok(Ok(end))
    }
}

/// Where the next byte is that is wanted.
fn find(text: &[u8], from: usize, wanted: impl Fn(u8) -> bool) -> Option<usize> {
    let found = text[from..].iter().position(|byte| wanted(*byte));
    found.map(|place| from + place)
}

/// The letters, digits and underscores at the beginning, and the rest.
fn word(text: &[u8]) -> (&[u8], &[u8]) {
    let is_word = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let end = text.iter().position(|byte| !is_word(byte));
    text.split_at(end.unwrap_or(text.len()))
}

/// The server has room for so many bytes of a line with `#`, of a name, of parameters with their
/// parentheses, and of code with its braces: what runs a function copies parts of it.
const LONGEST_DIRECTIVE: usize = 4095;
const LONGEST_NAME: usize = 254;
const LONGEST_PARAMETERS: usize = 254;
const LONGEST_CODE: usize = 4095;

/// Reads `name (parameters) { code }` behind a `>`, which is at `at`, and gives where it ends.
fn function(text: &[u8], start: usize, at: Place) -> Result<(Function, usize), &'static str> {
    let (name, rest) = word(without_space(&text[start..]));
    if rest.is_empty() {
        return Err("a function has no name");
    }
    if name.len() > LONGEST_NAME {
        return Err("the name of a function is too long");
    }
    let rest = without_space(rest);
    let parameters = between(rest, b'(', b')').ok_or("a function has no parameters")?;
    if parameters.len() + 2 > LONGEST_PARAMETERS {
        return Err("the parameters of a function are too long");
    }
    let rest = without_space(&rest[parameters.len() + 2..]);
    let code = between(rest, b'{', b'}').ok_or("a function has no code")?;
    if code.len() + 2 > LONGEST_CODE {
        return Err("the code of a function is too long");
    }
    let before_code = &text[start..text.len() - rest.len()];
    let lines = before_code.iter().filter(|byte| **byte == b'\n').count();
    let rest = &rest[code.len() + 2..];
    let function = Function {
        name: name.into(),
        parameters: parameters.into(),
        code: code.into(),
        code_line: at.line + lines,
        at,
    };
    Ok((function, text.len() - rest.len()))
}

/// What is between two brackets that belong together: `GetBtwChars`. Those in quotes and
/// comments do not count.
fn between(text: &[u8], open: u8, close: u8) -> Option<&[u8]> {
    if text.first() != Some(&open) {
        return None;
    }
    let mut depth = 0;
    let mut quoted = false;
    let mut at = 0;
    while let Some(byte) = text.get(at) {
        match *byte {
            byte if byte == open => depth += usize::from(!quoted),
            byte if byte == close && !quoted => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[1..at]);
                }
            }
            b'"' => quoted = !quoted,
            // Also in quotes, so a quote with an address of the web never ends.
            b'/' if text.get(at + 1) == Some(&b'/') => {
                at = find(text, at, |byte| matches!(byte, b'\n' | b'\r'))?;
            }
            _ => {}
        }
        at += 1;
    }
    None
}
