//! A line that somebody types, in the C++ server (`drive/commands.c`) and in `game::commands`:
//! the same character with the same others around them, and what came of it on each side.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command as Process, Stdio};

use game::commands::{
    Actor, Argument, Call, Command, CommandNumber, Groups, Handler, Hearers, Holder, Log, Outcome,
    Rights, Scene, Speaker, Taker, Watched, Whose, Words, interpret, starts_at,
};
use game::save::{self, Alias, ShortText};
use game::world::live::{Aliases, Slot};
use rules::position::Position;
use server::crash::LastLines;

// structs.h
pub const AWAY: i64 = 1 << 18; // PLR_AFK
pub const LOGGED: i64 = 1 << 19; // PLR_LOGALL
pub const HIDING: i64 = 1 << 20; // AFF_HIDE
pub const PARALYSED: i64 = 1 << 14; // AFF_PARALYSIS

/// Something about the character that a test sets, or that somebody who hears a line changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Frozen(bool),
    Connected(bool),
    /// 0 for a player, 1 for a monster, 2 for a player in the shape of one.
    Body(i64),
    /// 0 or 1, or -1 for none.
    Room(i64),
    /// Of [`AWAY`] and [`LOGGED`].
    Flags(i64),
    /// Of [`HIDING`] and [`PARALYSED`].
    Affected(i64),
    Chameleon(bool),
    /// By its number, also one that has no name.
    Position(i64),
    /// Of the body.
    Trust(i64),
    /// Somebody else is behind the character, with a level, trust and groups of their own.
    Behind(bool),
    RealTrust(i64),
    Level(i64),
    Groups(i64),
    Editing(bool),
}

impl Change {
    fn words(self) -> (&'static str, i64) {
        match self {
            Change::Frozen(on) => ("frozen", on.into()),
            Change::Connected(on) => ("connected", on.into()),
            Change::Body(body) => ("monster", body),
            Change::Room(room) => ("room", room),
            Change::Flags(flags) => ("flags", flags),
            Change::Affected(flags) => ("affected", flags),
            Change::Chameleon(on) => ("chameleon", on.into()),
            Change::Position(position) => ("position", position),
            Change::Trust(trust) => ("trust", trust),
            Change::Behind(on) => ("behind", on.into()),
            Change::RealTrust(trust) => ("real_trust", trust),
            Change::Level(level) => ("level", level),
            Change::Groups(groups) => ("groups", groups),
            Change::Editing(on) => ("editing", on.into()),
        }
    }

    /// The same as a statement of a program, for those that a program can do.
    fn statement(self) -> String {
        match self {
            Change::Room(room) => format!("SendCharToRoom(ch, {})", 3001 + room),
            Change::Flags(flags) => format!("SetFlags(ch, \"PC\", {flags})"),
            Change::Affected(flags) => format!("SetFlags(ch, \"Aff\", {flags})"),
            _ => panic!("no program does {self:?}"),
        }
    }
}

/// An argument in the head of a program: [`Argument`] with its own text.
#[derive(Clone, Debug, PartialEq)]
pub enum Head {
    Number(i64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub head: Vec<Head>,
    /// [`Change::Room`], [`Change::Flags`] or [`Change::Affected`].
    pub then: Option<Change>,
    /// The room, 0 or 1, that a monster goes to itself.
    pub goes: Option<usize>,
    pub returns: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Special {
    pub then: Option<Change>,
    pub takes: bool,
}

/// Somebody or something that may take a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub holder: Holder,
    /// The room, 0 or 1, or the place where it is worn. Those with the same are in a list, in the
    /// order in which they are in [`World::owners`].
    pub place: usize,
    pub program: Option<Program>,
    pub special: Option<Special>,
}

/// The character, who is a player on foot in room 0 before the changes, and the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub character: Vec<Change>,
    /// Word and line.
    pub aliases: Vec<(Vec<u8>, Vec<u8>)>,
    pub owners: Vec<Owner>,
    /// Somebody else has the character do the line, and nobody has typed it.
    pub is_handed_on: bool,
    /// As if the server had started with -s.
    pub no_specials: bool,
}

/// What happened to a line, in this order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The character, or another player in the room, was told this.
    Text(String),
    /// The special procedure of an owner was called.
    Asked(usize, CommandNumber, String),
    /// The handler of the command at this place in the table was called.
    Ran(usize, CommandNumber, String),
}

/// What came of a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Result {
    pub events: Vec<Event>,
    /// What the server's log keeps, and what the log for a crash does.
    pub log: Vec<String>,
    pub recent: String,
    /// Position, room, flags, what affects them, and whether they edit a file.
    pub end: [i64; 5],
}

/// Bytes, for a person to read: each byte is one character.
fn readable(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

impl Result {
    fn told(&mut self, text: &str) {
        match self.events.last_mut() {
            Some(Event::Text(before)) => before.push_str(text),
            _ => self.events.push(Event::Text(text.to_owned())),
        }
    }

    /// The driver has the real handler of `chpwd`: put that it ran in the place of what that said.
    /// It knows no players. What it was given cannot be seen: see [`Port::run`].
    fn name_chpwd(&mut self) {
        let Some(Event::Text(text)) = self.events.last_mut() else {
            return;
        };
        for said in ["usage: chpwd <name> <passwd>\n\r", "No such player\n\r"] {
            if let Some(before) = text.strip_suffix(said) {
                *text = before.to_owned();
                if text.is_empty() {
                    self.events.pop();
                }
                let mut all = Command::all().enumerate();
                let (place, chpwd) = all.find(|(_, c)| c.handler() == Handler::Passwd).unwrap();
                let ran = Event::Ran(place, chpwd.number(), UNSEEN.to_owned());
                self.events.push(ran);
                return;
            }
        }
    }
}

const UNSEEN: &str = "not seen";

// ---- The C++ server ----

pub struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    folder: PathBuf,
}

pub fn hex(bytes: &[u8]) -> String {
    match bytes {
        [] => "-".to_owned(),
        _ => bytes.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

pub(crate) fn unhex(hex: &str) -> Vec<u8> {
    let digits = hex.strip_prefix('-').unwrap_or(hex).as_bytes().chunks(2);
    digits
        .map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap())
        .collect()
}

impl Server {
    /// `program` is `drive/commands.c`, built.
    pub fn new(program: &Path) -> Server {
        let folder = crate::scratch("commands");
        let mut process = Process::new(program)
            .arg(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Server {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
            folder,
        }
    }

    /// The lines that the driver answers a request with.
    fn answer(&mut self) -> std::result::Result<Vec<String>, String> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if self.output.read_line(&mut line).unwrap() == 0 {
                let status = self.process.wait().unwrap();
                return Err(format!("the server ended with {status} after {lines:?}"));
            }
            match line.trim_end() {
                "" => return Ok(lines),
                line => lines.push(line.to_owned()),
            }
        }
    }

    /// The places in the table of the commands that these words select.
    pub fn find(&mut self, words: &[Vec<u8>]) -> Vec<Option<usize>> {
        let mut found = Vec::new();
        // No more at once than the pipes hold.
        for some in words.chunks(500) {
            let requests: String = some.iter().map(|w| format!("find {}\n", hex(w))).collect();
            self.input.write_all(requests.as_bytes()).unwrap();
            for _ in some {
                let answer = self.answer().unwrap();
                found.push(answer[0].parse().ok());
            }
        }
        found
    }

    /// What somebody is told, and the lines that the server takes from them, if they send this in
    /// so many reads: `(kind, bytes)` with the kinds in the head of the driver, for each read.
    pub fn typed(&mut self, reads: &[Vec<u8>]) -> Vec<Vec<(String, Vec<u8>)>> {
        let sent: String = reads.iter().map(|read| format!(" {}", hex(read))).collect();
        writeln!(self.input, "typed{sent}").unwrap();
        let answer = self.answer().unwrap();
        let mut answers = answer.split(|line| line == "read");
        assert!(answers.next_back().unwrap().is_empty(), "unfinished read");
        answers
            .map(|lines| {
                let split = |line: &String| {
                    let (kind, bytes) = line.split_once(' ').unwrap();
                    (kind.to_owned(), unhex(bytes))
                };
                lines.iter().map(split).collect()
            })
            .collect()
    }

    /// Err is how the server ended, if it did.
    pub fn interpret(&mut self, world: &World, line: &[u8]) -> std::result::Result<Result, String> {
        let mut text = "new\n".to_owned();
        if world.no_specials {
            text.push_str("set no_specials 1\n");
        }
        for change in &world.character {
            let (what, value) = change.words();
            text += &format!("set {what} {value}\n");
        }
        for (word, line) in &world.aliases {
            text += &format!("alias {} {}\n", hex(word), hex(line));
        }
        for (n, owner) in world.owners.iter().enumerate() {
            let holder = match owner.holder {
                Holder::Room => "room",
                Holder::Monsters => "monster",
                Holder::Floor => "floor",
                Holder::Carried => "carried",
                Holder::Worn => "worn",
            };
            let program = match &owner.program {
                None => "- - -".to_owned(),
                Some(program) => {
                    let head: Vec<String> = program.head.iter().map(Head::source).collect();
                    let mut then = program.then.map_or(String::new(), Change::statement);
                    if let Some(room) = program.goes {
                        then += &format!("\n  SendCharToRoom(me, {})", 3001 + room);
                    }
                    let returns = program.returns.map_or(String::new(), |n| n.to_string());
                    let words = [head.join(", "), returns, then];
                    words.map(|word| hex(word.as_bytes())).join(" ")
                }
            };
            let special = match &owner.special {
                None => "-1 -".to_owned(),
                Some(Special { then, takes }) => {
                    let then = then.map(Change::words);
                    let then = then.map_or("-".to_owned(), |(what, n)| format!("{what}={n}"));
                    format!("{} {then}", u8::from(*takes))
                }
            };
            text += &format!("owner {n} {holder} {} {program} {special}\n", owner.place);
        }
        let requests = text.lines().count();
        let who = if world.is_handed_on { "has" } else { "do" };
        text += &format!("{who} {}\n", hex(line));
        // It says what is wrong with them itself, by ending.
        let _ = self.input.write_all(text.as_bytes());
        for _ in 0..requests {
            assert_eq!(self.answer()?, [""; 0]);
        }
        Ok(Self::result(&self.answer()?))
    }

    fn result(lines: &[String]) -> Result {
        let mut result = Result::default();
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            let bytes = |n: usize| readable(&unhex(words[n]));
            let number = || CommandNumber(words[2].parse().unwrap());
            match words[0] {
                "text" => result.told(&bytes(1)),
                "special" => {
                    assert_eq!(words.len(), 4, "{line}");
                    let owner = words[1].parse().unwrap();
                    result.events.push(Event::Asked(owner, number(), bytes(3)));
                }
                "run" => {
                    assert_eq!(words.len(), 4, "{line}");
                    let place = words[1].parse().unwrap();
                    result.events.push(Event::Ran(place, number(), bytes(3)));
                }
                "log" => result.log.push(bytes(1)),
                "recent" => result.recent = bytes(1),
                "end" => {
                    let numbers = words[1..].iter().map(|word| word.parse().unwrap());
                    result.end = numbers.collect::<Vec<i64>>().try_into().unwrap();
                }
                _ => panic!("no such answer: {line}"),
            }
        }
        result.name_chpwd();
        result
    }
}

impl Head {
    fn source(&self) -> String {
        match self {
            Head::Number(number) => number.to_string(),
            Head::Text(text) => text.clone(),
        }
    }

    fn argument(&self) -> Argument<'_> {
        match self {
            Head::Number(number) => Argument::Number(*number),
            Head::Text(text) => Argument::Text(text.as_bytes()),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

// ---- The Rust one ----

/// What `game::commands` makes of the line, and what it says itself about that.
pub fn interpreted(world: &World, line: &[u8]) -> (Outcome, Result) {
    let mut port = Port::new(world);
    let whose = match world.is_handed_on {
        true => Whose::HANDED_ON,
        false => crate::typed::typed(),
    };
    let outcome = interpret(&mut port, line, whose);
    let Port {
        is,
        recent,
        mut result,
        ..
    } = port;
    result.recent = recent
        .entries()
        .flatten()
        .copied()
        .map(char::from)
        .collect();
    let editing = i64::from(is.editing);
    result.end = [is.position, is.room, is.flags, is.affected, editing];
    (outcome, result)
}

/// As in interpreted, when a nested action in this callback requires recovery.
pub fn interrupted_at(world: &World, line: &[u8], at: Taker) -> (Outcome, Vec<Event>) {
    let mut port = Port::new(world);
    port.stop_at = Some(at);
    let outcome = interpret(&mut port, line, crate::typed::typed());
    (outcome, port.result.events)
}

/// What the character is like: the fields of `char_data` that [`Change`] sets.
struct Is {
    frozen: bool,
    connected: bool,
    body: i64,
    room: i64,
    flags: i64,
    affected: i64,
    chameleon: bool,
    position: i64,
    own: Rights,
    behind: Option<Rights>,
    editing: bool,
}

impl Is {
    fn change(&mut self, change: Change) {
        let real = self.behind.as_mut().unwrap_or(&mut self.own);
        match change {
            Change::Frozen(on) => self.frozen = on,
            Change::Connected(on) => self.connected = on,
            Change::Body(body) => self.body = body,
            Change::Room(room) => self.room = room,
            Change::Flags(flags) => self.flags = flags,
            Change::Affected(flags) => self.affected = flags,
            Change::Chameleon(on) => self.chameleon = on,
            Change::Position(position) => self.position = position,
            Change::Trust(trust) => self.own.trust = trust as i8,
            Change::Behind(on) => self.behind = on.then(Rights::default),
            Change::RealTrust(trust) => real.trust = trust as i8,
            Change::Level(level) => real.level = level as u8,
            Change::Groups(groups) => real.groups = Groups(groups),
            Change::Editing(on) => self.editing = on,
        }
    }

    fn awake(&self) -> bool {
        self.position > Position::Sleeping as i64 && self.affected & PARALYSED == 0
    }
}

struct Port<'a> {
    world: &'a World,
    aliases: Aliases,
    is: Is,
    /// By holder, and room or place where it is worn: their numbers, in order.
    lists: BTreeMap<(Holder, usize), Vec<usize>>,
    stop_at: Option<Taker>,
    stopped: bool,
    recent: LastLines,
    result: Result,
}

impl<'a> Port<'a> {
    fn new(world: &'a World) -> Port<'a> {
        let mut is = Is {
            frozen: false,
            connected: true,
            body: 0,
            room: 0,
            flags: 0,
            affected: 0,
            chameleon: false,
            position: Position::Standing as i64,
            own: Rights::default(),
            behind: None,
            editing: false,
        };
        for change in &world.character {
            is.change(*change);
        }
        let mut aliases = save::Aliases::default();
        for (word, line) in &world.aliases {
            let [word, line] = [word, line].map(|text| ShortText::cut(text).0);
            // `!` as a word means that there is none.
            if let Some(alias) = Alias::new(word, line) {
                aliases.add(alias).expect("a save has room for more");
            }
        }
        let mut lists: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (n, owner) in world.owners.iter().enumerate() {
            let list = lists.entry((owner.holder, owner.place)).or_default();
            list.push(n);
        }
        Port {
            world,
            aliases: Aliases::of_save(&aliases),
            is,
            lists,
            stop_at: None,
            stopped: false,
            recent: LastLines::default(),
            result: Result::default(),
        }
    }

    /// To the character, as `act` does it: not to somebody who is not awake.
    fn act_to_them(&mut self, text: &str) {
        if self.is.connected && self.is.awake() {
            self.result.told(text);
        }
    }

    /// To the other player who is in each room.
    fn tell_the_room(&mut self, text: &str) {
        if self.is.room >= 0 {
            self.result.told(text);
        }
    }
}

/// The positions by their numbers in structs.h.
fn position(number: i64) -> Option<Position> {
    let mut all = crate::position::POSITIONS.iter().map(|(p, _)| *p);
    all.find(|p| *p as i64 == number)
}

impl Hearers for Port<'_> {
    type Owner = usize;
    type List = (Holder, usize);

    fn interrupted(&self) -> bool {
        self.stopped
    }

    fn speaker(&self) -> Option<Speaker> {
        Some(Speaker {
            player: self.is.body != 1,
            somewhere: self.is.room >= 0,
        })
    }

    fn lists(&self, holder: Holder) -> Vec<(Holder, usize)> {
        let places = match holder {
            Holder::Worn => 0..Slot::ALL.len(),
            Holder::Carried => 0..1,
            _ => {
                let room = usize::try_from(self.is.room).expect("they are in a room");
                room..room + 1
            }
        };
        places.map(|place| (holder, place)).collect()
    }

    fn members(&self, list: (Holder, usize)) -> Vec<usize> {
        self.lists.get(&list).cloned().unwrap_or_default()
    }

    fn list_of(&self, owner: usize) -> Option<(Holder, usize)> {
        let mut lists = self.lists.iter();
        lists.find_map(|(list, members)| members.contains(&owner).then_some(*list))
    }

    fn program(&mut self, owner: usize, words: &Words) -> Option<i64> {
        let program = self.world.owners[owner].program.as_ref()?;
        let head: Vec<Argument> = program.head.iter().map(Head::argument).collect();
        let at = starts_at(&head, &words.word, |_| {})?;
        let started = program.head[at].source();
        let (word, argument) = (readable(&words.word), readable(words.argument));
        self.tell_the_room(&format!("program {owner} {started}|{word}|{argument}\n\r"));
        if let Some(change) = program.then {
            self.is.change(change);
        }
        if let Some(room) = program.goes {
            for list in self.lists.values_mut() {
                list.retain(|n| *n != owner);
            }
            let list = self.lists.entry((Holder::Monsters, room)).or_default();
            list.insert(0, owner);
        }
        self.stopped |= self.stop_at == Some(Taker::Program(self.world.owners[owner].holder));
        program.returns
    }
}

impl Scene for Port<'_> {
    fn actor(&self) -> Option<Actor> {
        let is = &self.is;
        let trust = if is.body == 0 { is.own.trust } else { 0 };
        Some(Actor {
            frozen: is.frozen,
            connected: is.connected,
            away: is.flags & AWAY != 0,
            hidden: is.affected & HIDING != 0 && !is.chameleon,
            paralysed: is.affected & PARALYSED != 0,
            position: position(is.position),
            watched: match trust {
                _ if is.flags & LOGGED != 0 => Watched::ByAGod,
                1..=9 => Watched::AsAGod,
                _ => Watched::No,
            },
            own: is.own,
            behind: is.behind.unwrap_or(is.own),
        })
    }

    fn aliases(&self) -> Option<&Aliases> {
        Some(&self.aliases)
    }

    fn has_specials(&self) -> bool {
        !self.world.no_specials
    }

    fn special(&mut self, owner: usize, number: CommandNumber, argument: &[u8]) -> bool {
        let Some(special) = &self.world.owners[owner].special else {
            return false;
        };
        let asked = Event::Asked(owner, number, readable(argument));
        self.result.events.push(asked);
        if let Some(change) = special.then {
            self.is.change(change);
        }
        self.stopped |= self.stop_at == Some(Taker::Special(self.world.owners[owner].holder));
        special.takes
    }

    fn place(&mut self) {
        self.is.room = 0;
    }

    fn come_back(&mut self) {
        self.is.flags &= !AWAY;
        self.tell("You return to the keyboard.\n\r");
        self.tell_the_room("Shape returns to the keyboard.\n\r");
    }

    fn betray(&mut self) {
        self.is.affected &= !HIDING;
        let [them, others] = game::commands::BETRAYED;
        self.act_to_them(&format!("{them}\n\r"));
        let others = others.replace("$n", "Shape").replace("$s", "its");
        self.tell_the_room(&format!("{}\n\r", others.replace("$m", "it")));
    }

    fn tell(&mut self, text: &'static str) {
        if self.is.connected {
            self.result.told(text);
        }
    }

    fn log(&mut self, log: Log, line: &[u8]) {
        let real = if self.is.behind.is_some() {
            "Behind"
        } else {
            "Hero"
        };
        match log {
            Log::Recent => self.recent.add(log.entry(b"Shape", line)),
            _ => {
                let entry = log.entry(real.as_bytes(), line);
                self.result.log.push(readable(&entry));
            }
        }
    }

    fn run(&mut self, call: Call) {
        let place = Command::all().position(|command| command == call.command());
        let argument = match call.command().handler() {
            // The real one, which does nothing for a monster, or a player in the shape of one, and
            // is not heard by somebody who is not connected.
            Handler::Passwd if self.is.body != 0 || !self.is.connected => return,
            Handler::Passwd => UNSEEN.to_owned(),
            _ => readable(call.argument()),
        };
        let ran = Event::Ran(place.unwrap(), call.command().number(), argument);
        self.result.events.push(ran);
        // Without the variables that the real one also puts into the line.
        if call.command().handler() == Handler::Vprint {
            interpret(self, call.argument(), call.whose());
        }
    }
}
