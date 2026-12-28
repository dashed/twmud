//! The game around the programs in Rust, for one history that the C++ server has played.
//!
//! [`Host`] goes along the server's trace. Each time that a program asks for something or does
//! something, the next line of the trace must be the same call with the same arguments, and the
//! program gets the answer that the server gave. What a program changes itself, and whom it finds
//! in a list, is asked of a copy of the world here, which must be the same as the server's at
//! every call.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use game::commands::{self, Audience, Hearers, Holder, Speaker, Words};
use game::effects::change::Flags;
use game::find::{is_named, unseen};
use game::moment::{Acting, Deaths, Here, Holds, Moment};
use game::program::{
    Act, ActIn, ActingIn, Being, CharacterFlags, CharacterNumber, CharacterText, Description,
    Entry, From, Handled, ItemFlags, ItemNumber, ItemText, OfZone, Origin, Owner, OwnerHere,
    PLACES_TO_WEAR, Pile, Programs, Time, Value, ValueIn, VariablesIn, World, Wrong, old,
};
use game::random::{Chances, Random};
use game::world::flags::{AffectFlags, MonsterFlags};
use game::world::live::{Habits, Unbound};
use game::world::number::{self, RoomNumber, ZoneNumber};
use rules::experience;
use rules::life::Living;

use super::complaint::Log;
use super::play::{About, Event, Fire, Hex, Known, Request, from_hex};
use super::tables::Tables;
use super::thing::{Id, Memory, Thing, What, Where, Who};

mod lives;
use lives::{LastWords, Lives};

/// `ACT_ISNPC`, `ACT_IMMORTAL` and `ACT_POLYSELF`; `AFF_PARALYSIS` and `AFF_CHARM`.
const IS_MONSTER: i64 = 1 << 3;
const IS_IN_SHAPE: i64 = 1 << 14;
const IS_PARALYSED: i64 = 0x4000;
const IS_CHARMED: i64 = 0x40_0000;
const STUNNED: i64 = 3;
const SLEEPING: i64 = 4;
const STANDING: i64 = 8;
/// `PULSE_MOBILE`
const PULSES_OF_A_ROUND: i64 = 10;
/// `MAX_ROOMS`, and `HUNT_THRU_DOORS | HUNT_GLOBAL`.
const HOW_FAR: &str = "10000 3";

/// The rest of what the server did.
struct Trace<'a> {
    lines: &'a [String],
    at: usize,
    /// Everybody and everything as the server last described them.
    said: BTreeMap<Id, (Thing, Thing)>,
    /// Whether this or the copy in the [`Host`] is another one since they were last compared.
    has_changed: bool,
    /// How often the server's programs changed somebody or something.
    changes: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Compare,
    Walk,
    Remembers,
}

/// A walk compares the command Rust gave with what the model expects.
/// It may need to stop when the C++ trace has a different command.
struct DifferentCommand;

fn command_call(who: Who, line: &[u8]) -> String {
    format!("? command {} 1 {}", who.0, Hex(line))
}

pub struct Host<'a> {
    tables: &'a Tables,
    programs: &'a Programs,
    history: &'a [Request],
    trace: RefCell<Trace<'a>>,
    /// The same as the programs here have changed it.
    now: BTreeMap<Id, Thing>,
    seen: BTreeMap<Who, Act<Who, What>>,
    commands: usize,
    time: Time,
    pulse: i64,
    /// The zone whose program runs, for the log.
    zone: Option<ZoneNumber>,
    reached: Reached,
    /// What was asked and done here, and who left.
    notes: Notes,
    mode: Mode,
    /// The exact command marker of a new speech program started during its owner's death.
    unasked: Option<(Who, String)>,
    /// Who is there, also after a departure and a fresh arrival.
    lives: Option<Box<Lives>>,
}

/// Lines as the server's trace has them.
pub type Notes = Rc<RefCell<Vec<String>>>;

/// A character after the last callback. The surrounding game supplies the limits.
pub struct Survivor {
    pub room: i64,
    pub experience: i64,
    pub hit: i64,
    pub mana: i64,
    pub max_hit: i64,
    pub max_mana: i64,
}

impl Survivor {
    fn read(now: &Thing, limits: &Thing) -> Self {
        Self {
            room: now.number("room"),
            experience: now.number("exp"),
            hit: now.number("hit"),
            mana: now.number("mana"),
            max_hit: limits.number("maxhit"),
            max_mana: limits.number("maxmana"),
        }
    }

    /// The last description of this character from drive/programs.c.
    pub fn from_trace(who: i64, lines: &[String]) -> Self {
        assert!(lines.last().is_some_and(|last| last == "over"));
        let marker = format!("c {who} ");
        let gone = format!("! gone c {who}");
        for line in lines.iter().rev() {
            if let Some(fields) = line.strip_prefix("! ").or_else(|| line.strip_prefix("= "))
                && let Some(fields) = fields.strip_prefix(&marker)
            {
                let (now, limits) = Thing::read(&fields.split(' ').collect::<Vec<_>>());
                return Self::read(&now, &limits);
            }
            assert_ne!(line, &gone);
        }
        panic!("no character {who}")
    }
}

/// The most that a history came to.
#[derive(Clone, Debug, Default)]
pub struct Reached {
    /// What the programs did. That a random number was drawn is not enough: a trigger may do that
    /// and then start nothing.
    pub calls: usize,
    /// The lines that they had somebody do.
    pub lines: Vec<Vec<u8>>,
    /// What they wrote to the log themselves.
    pub said: Vec<Vec<u8>>,
    /// How often they changed somebody or something without a call.
    pub changes: usize,
    /// The lines in their files where something was wrong. The server does not say them.
    pub complaints: Vec<u32>,
    /// How often somebody or something left, and a trigger was fired by a command.
    pub gone: usize,
    pub nested: usize,
    /// Whether so many were there that no trigger was started any more.
    pub full: bool,
}

impl Reached {
    /// Whether any program ran so far that somebody could see it. A complaint is not enough: one
    /// that never begins is complained of, too.
    pub fn did_something(&self) -> bool {
        self.done() > 0
    }

    fn done(&self) -> usize {
        self.calls + self.said.len() + self.changes
    }
}

impl<'a> Trace<'a> {
    fn peek(&self) -> &'a str {
        let line = self.lines.get(self.at);
        line.map_or("the end of the trace", |line| line.as_str())
    }

    /// What the server says that its programs have changed.
    fn take_said(&mut self) {
        while let Some(line) = self.peek().strip_prefix("= ") {
            let words: Vec<&str> = line.split(' ').collect();
            let id = Id::read(words[0], words[1]);
            self.said.insert(id, Thing::read(&words[2..]));
            self.has_changed = true;
            self.changes += 1;
            self.at += 1;
        }
    }

    /// Where it is, for a message.
    #[track_caller]
    fn fail(&self, wanted: &str) -> ! {
        let from = self.at.saturating_sub(40);
        let mut text = String::new();
        for (place, line) in self.lines.iter().enumerate().take(self.at + 4).skip(from) {
            let mark = if place == self.at { "->" } else { "  " };
            text += &format!("{mark} {}\n", readable(line));
        }
        panic!("Rust: {}\nand the server:\n{text}", readable(wanted));
    }
}

/// A line with its texts as letters.
pub fn readable(line: &str) -> String {
    let word = |word: &str| {
        let (name, text) = word.rsplit_once('=').unwrap_or(("", word));
        let is_hex = text.len() >= 4
            && text.len().is_multiple_of(2)
            && text.bytes().all(|byte| byte.is_ascii_hexdigit())
            && text
                .bytes()
                .any(|byte| byte.is_ascii_alphabetic() || text.len() > 6);
        if !is_hex {
            return word.to_owned();
        }
        let text = String::from_utf8_lossy(&from_hex(text)).into_owned();
        if name.is_empty() {
            format!("{text:?}")
        } else {
            format!("{name}={text:?}")
        }
    };
    line.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

impl<'a> Host<'a> {
    pub fn new(
        tables: &'a Tables,
        programs: &'a Programs,
        history: &'a [Request],
        lines: &'a [String],
    ) -> Host<'a> {
        let trace = Trace {
            lines,
            at: 0,
            said: BTreeMap::new(),
            has_changed: true,
            changes: 0,
        };
        Host {
            tables,
            programs,
            history,
            trace: RefCell::new(trace),
            now: BTreeMap::new(),
            seen: BTreeMap::new(),
            commands: 0,
            time: Time {
                hour: 0,
                day: 0,
                month: 0,
                year: 0,
            },
            pulse: 1,
            zone: None,
            reached: Reached::default(),
            notes: Notes::default(),
            mode: Mode::Compare,
            unasked: None,
            lives: None,
        }
    }

    /// Writes down what is asked and done here, also when that is not what the server did.
    pub fn noting(mut self, notes: Notes) -> Host<'a> {
        self.notes = notes;
        self
    }

    /// Use real handles behind the programs. The trace still supplies their names and actions.
    pub fn with_live_handles(mut self) -> Host<'a> {
        self.lives = Some(Box::new(Lives::new(LastWords::Standing)));
        self
    }

    /// Play through the first different command. Rust refuses some orders
    /// that C++ allows while somebody is dying. The deliberate mistake
    /// counts departed characters as present. Other failures must reach the test.
    pub fn walk(mut self, remembers: bool, unasked: Option<(Known, String)>) -> Vec<String> {
        self.unasked = unasked.map(|(n, line)| (Who(n), command_call(Who(n), line.as_bytes())));
        self.mode = if remembers {
            Mode::Remembers
        } else {
            Mode::Walk
        };
        self.lives = Some(Box::new(Lives::new(LastWords::Killed)));
        let notes = self.notes.clone();
        let result = panic::catch_unwind(AssertUnwindSafe(|| self.play()));
        if let Err(why) = result
            && !why.is::<DifferentCommand>()
        {
            panic::resume_unwind(why);
        }
        notes.take()
    }

    fn dies(&mut self, who: Who) -> Fallen {
        if let Some(lives) = &mut self.lives {
            lives.dies(who);
        }
        Fallen(who)
    }

    /// Either they vanish in the middle of the program or their command goes on to the burial.
    fn has_died(&mut self, fallen: &Fallen) {
        if let Some(lives) = &mut self.lives {
            lives.told(fallen.0);
        }
    }

    /// Goes through the whole history.
    pub fn play(mut self) -> Reached {
        self.play_all();
        self.reached
    }

    /// Play the same history and keep the resulting state in Rust.
    pub fn survivor(mut self, who: i64) -> Survivor {
        self.play_all();
        let id = Id::Character(who);
        let trace = self.trace.borrow();
        Survivor::read(self.thing(id), &trace.said[&id].1)
    }

    fn play_all(&mut self) {
        for request in self.history {
            match request {
                Request::Time(hour, day, month, year) => {
                    self.time = Time {
                        hour: *hour,
                        day: *day,
                        month: *month,
                        year: *year,
                    };
                }
                Request::Pulse(pulse) => self.pulse = *pulse,
                Request::Fire(fire) => {
                    self.skip_programs();
                    self.others_changed();
                    self.fire(&mut Moment::begins(), fire);
                }
                _ => {}
            }
        }
        self.skip_programs();
        self.expect("over");
        self.reached.changes = self.trace.get_mut().changes;
    }

    /// The driver repeats the programs that a history brings.
    fn skip_programs(&self) {
        let mut trace = self.trace.borrow_mut();
        let about_a_file = ["program\t", "constant\t", "load "];
        while about_a_file
            .iter()
            .any(|kind| trace.peek().starts_with(kind))
        {
            trace.at += 1;
        }
    }

    // ---- The two worlds ----

    fn absent(mode: Mode, id: Id) -> ! {
        // With --remembers the program may try to name a departed character
        // before it gives the next command. The trace no longer describes them.
        if mode == Mode::Remembers && matches!(id, Id::Character(_)) {
            panic::resume_unwind(Box::new(DifferentCommand));
        }
        panic!("{id:?} is gone")
    }

    fn thing(&self, id: Id) -> &Thing {
        self.now
            .get(&id)
            .unwrap_or_else(|| Self::absent(self.mode, id))
    }

    fn set_number_of(&mut self, who: Who, what: CharacterNumber, value: i64) {
        let name = field(what).unwrap_or_else(|name| panic!("{name} is set"));
        self.thing_mut(Id::Character(who.0)).set_number(name, value);
    }

    fn thing_mut(&mut self, id: Id) -> &mut Thing {
        self.trace.get_mut().has_changed = true;
        self.now
            .get_mut(&id)
            .unwrap_or_else(|| Self::absent(self.mode, id))
    }

    /// The room that somebody is in.
    fn place(&self, who: Who) -> i64 {
        self.who(who).number("room")
    }

    fn carried(&self, who: Who) -> Vec<What> {
        let carried = self.who(who).list("carrying").iter();
        carried.copied().map(What).collect()
    }

    fn worn_at(&self, who: Who, place: usize) -> Option<What> {
        self.who(who).pair("worn", place).map(What)
    }

    fn who(&self, who: Who) -> &Thing {
        self.thing(Id::Character(who.0))
    }

    fn what(&self, what: What) -> &Thing {
        self.thing(Id::Item(what.0))
    }

    /// What the server has said of somebody follows from the rest, so it is not in the copy.
    fn follows(&self, id: Id, name: &str) -> i64 {
        self.trace.borrow().said[&id].1.number(name)
    }

    /// Variables as they are now: whoever is gone is nobody.
    fn settled(&self, memory: &Memory) -> Memory {
        let mut settled = Memory::default();
        let all: Vec<_> = memory.iter().collect();
        for (name, value) in all.into_iter().rev() {
            let value = match value {
                Value::Character(who) => Value::Character(who.filter(|who| self.holds(*who))),
                Value::Item(item) => Value::Item(item.filter(|item| self.holds(*item))),
                value => value.clone(),
            };
            settled.set(name, value);
        }
        settled
    }

    /// Reads what the language has written itself since the last call, and compares: all of it
    /// must have been done here, and nothing else.
    fn compare(&self) {
        let mut trace = self.trace.borrow_mut();
        trace.take_said();
        if !trace.has_changed {
            return;
        }
        for (id, thing) in &self.now {
            let Some((said, _)) = trace.said.get(id) else {
                trace.fail(&format!("{id:?} is there"));
            };
            let mut mine = thing.clone();
            mine.memory = self.settled(&thing.memory);
            let differences = mine.differences(said);
            if !differences.is_empty() {
                trace.at = trace.at.saturating_sub(1);
                trace.fail(&format!("{id:?} has {}", differences.join("; ")));
            }
        }
        assert_eq!(self.now.len(), trace.said.len(), "somebody more is there");
        trace.has_changed = false;
    }

    /// Takes over what the rest of the server has changed.
    fn others_changed(&mut self) {
        let Host {
            trace,
            now,
            reached,
            notes,
            lives,
            mode,
            ..
        } = self;
        let trace = trace.get_mut();
        let mut remembered = Vec::new();
        while let Some(line) = trace.peek().strip_prefix("! ") {
            let words: Vec<&str> = line.split(' ').collect();
            trace.at += 1;
            trace.has_changed = true;
            if words[0] == "gone" {
                let id = Id::read(words[1], words[2]);
                if now.remove(&id).is_some()
                    && let Some(lives) = lives
                    && !(*mode == Mode::Remembers && matches!(id, Id::Character(_)))
                {
                    lives.gone(id);
                }
                trace.said.remove(&id);
                reached.gone += 1;
                notes.borrow_mut().push(format!("! {line}"));
                continue;
            }
            let id = Id::read(words[0], words[1]);
            let new = Thing::read(&words[2..]);
            let before = trace.said.insert(id, new.clone());
            match (now.get_mut(&id), before) {
                (Some(mine), Some((before, _))) => mine.follow(&before, &new.0),
                _ => {
                    if let Some(lives) = lives {
                        lives.meet(id);
                    }
                    now.insert(id, new.0.clone());
                }
            }
            remembered.push((id, new.0.memory));
        }
        if let Some(lives) = lives {
            lives.between_calls();
        }
        for (id, memory) in remembered {
            if self.now.contains_key(&id) && self.settled(&self.now[&id].memory) != memory {
                self.thing_mut(id).memory = memory;
            }
        }
    }

    /// The server describes one more room from now on.
    fn watches_a_room(&mut self) {
        self.compare();
        self.others_changed();
    }

    // ---- Calls ----

    fn expect(&self, line: &str) {
        self.compare();
        self.notes.borrow_mut().push(line.to_owned());
        let mut trace = self.trace.borrow_mut();
        if trace.peek() != line {
            if self.mode != Mode::Compare {
                panic::resume_unwind(Box::new(DifferentCommand));
            }
            trace.fail(line);
        }
        trace.at += 1;
    }

    /// Two calls of the server look at nothing but their arguments. Here they are no calls, and
    /// so it is looked at once whether they are right. What the server shows just before such a
    /// call is from the middle of what is one step here, so it is compared behind them.
    fn skip_pure(&self) {
        loop {
            let mut trace = self.trace.borrow_mut();
            let mut lines = trace.lines[trace.at..].iter();
            let next = lines.find(|line| !line.starts_with("= "));
            let pure = ["? isname ", "? get_obj_in_list_num "];
            if !next.is_some_and(|line| pure.iter().any(|call| line.starts_with(call))) {
                break;
            }
            trace.take_said();
            let words: Vec<&str> = trace.peek().split(' ').collect();
            let answer = |trace: &Trace| trace.lines[trace.at + 1].clone();
            match words[..] {
                ["?", "isname", name, names] => {
                    assert_eq!(answer(&trace), ": 1");
                    if !is_named(&from_hex(name), &from_hex(names)) {
                        trace.fail("this is not its name");
                    }
                }
                ["?", "get_obj_in_list_num", first, kind] => {
                    let [first, kind] = [first, kind].map(|word| word.parse::<i64>().unwrap());
                    let found = self.list_from(first).into_iter();
                    let mut found =
                        found.filter(|item| self.what(What(*item)).number("nr") == kind);
                    let found = format!(": {}", found.next().unwrap_or(0));
                    if found != answer(&trace) {
                        trace.fail(&found);
                    }
                }
                _ => unreachable!(),
            }
            trace.at += 2;
        }
        self.compare();
    }

    /// The items of the list that begins with this one.
    fn list_from(&self, first: i64) -> Vec<i64> {
        let lists = self.now.iter().filter_map(|(id, thing)| match id {
            Id::Character(_) => Some(thing.list("carrying")),
            Id::Room(_) => Some(thing.list("contents")),
            Id::Item(_) => Some(thing.list("contains")),
            Id::World => None,
        });
        let mut lists = lists.filter(|list| list.first() == Some(&first));
        lists.next().map(<[i64]>::to_vec).unwrap_or_default()
    }

    /// A call that changes nothing, and its answer.
    fn ask(&self, call: &str) -> i64 {
        self.skip_pure();
        self.expect(&format!("? {call}"));
        let mut trace = self.trace.borrow_mut();
        let Some(answer) = trace.peek().strip_prefix(": ") else {
            trace.fail("an answer");
        };
        trace.at += 1;
        answer.parse().unwrap()
    }

    fn ask_who(&self, call: &str) -> Option<Who> {
        Some(self.ask(call)).filter(|who| *who > 0).map(Who)
    }

    fn ask_what(&self, call: &str) -> Option<What> {
        Some(self.ask(call)).filter(|item| *item > 0).map(What)
    }

    /// A call that may change anything.
    fn call(&mut self, call: &str) -> i64 {
        self.skip_pure();
        self.expect(&format!("? {call}"));
        let is_drawn = call.starts_with("number ") || call.starts_with("dice ");
        self.reached.calls += usize::from(!is_drawn);
        self.others_changed();
        let mut trace = self.trace.borrow_mut();
        let Some(answer) = trace.peek().strip_prefix(":") else {
            trace.fail("an answer");
        };
        trace.at += 1;
        answer.trim().parse().unwrap_or(0)
    }

    // ---- Triggers ----

    /// Starts what the server started here, with what it was given.
    fn fire(&mut self, moment: &mut Moment, fire: &Fire) {
        self.expect(&format!("> {}", fire.name()));
        if self.is_full() {
            self.reached.full = true;
            return self.expect("full");
        }
        let is_there = |about: &About| match about {
            About::Character(who) => self.holds(Who(*who)),
            About::Item(item) => self.holds(What(*item)),
        };
        if !fire.about().iter().all(is_there) {
            return self.expect("<");
        }
        // What a command of a zone's program starts belongs to somebody else.
        let zone = self.zone.take();
        let result = self.start(moment, fire);
        self.zone = zone;
        self.skip_pure();
        match result {
            Some(result) => self.expect(&format!("< {result}")),
            None => self.expect("<"),
        }
    }

    /// Items that load others like themselves double with each round. The driver counts, too, and
    /// neither starts anything more.
    fn is_full(&self) -> bool {
        const MOST_THERE: usize = 300;
        let is_counted = |id: &&Id| matches!(id, Id::Character(_) | Id::Item(_));
        self.now.keys().filter(is_counted).count() > MOST_THERE
    }

    fn there(&self, who: i64) -> Option<Who> {
        Some(Who(who)).filter(|who| self.holds(*who))
    }

    fn start(&mut self, moment: &mut Moment, fire: &Fire) -> Option<i64> {
        let programs = self.programs;
        let old = programs.old();
        match fire {
            Fire::Who(name, who) => {
                let who = self.there(*who)?;
                match *name {
                    "greet2" => programs.greet(self, moment, who, None),
                    "random2" => programs.random(self, moment, who),
                    "entry2" => programs.entry(self, moment, who),
                    "greet" => old.greet(self, moment, who, None),
                    "random" => old.random(self, moment, who),
                    "entry" => old.entry(self, moment, who),
                    "acts" => old.react(self, moment, who),
                    "zdeath" => return Some(self.of_zone(moment, OfZone::Death, who)),
                    "zarena" => return Some(self.of_zone(moment, OfZone::Arena, who)),
                    "ztrack" => return Some(self.of_zone(moment, OfZone::Track, who)),
                    _ => panic!("{name}?"),
                }
            }
            Fire::Two(name, first, second) => {
                let other = self.there(*second);
                match *name {
                    "death2" => {
                        let fallen = self.dies(Who(*first));
                        programs.death(self, moment, &fallen, other);
                        self.has_died(&fallen);
                    }
                    "fight2" => programs.fight(self, moment, Who(*first), other),
                    "kill2" => programs.kill(self, moment, Who(*first), other?),
                    "ofight" => programs.fight_of_items(self, moment, Who(*first), other?),
                    "death" => {
                        let fallen = self.dies(Who(*first));
                        old.death(self, moment, &fallen, other);
                        // Theirs in the server, and up to the fight here: `game::fight`.
                        if self.holds(fallen.0) {
                            self.call(&format!("death_cry {first}"));
                        }
                        self.has_died(&fallen);
                    }
                    "fight" => old.fight(self, moment, Who(*first), other),
                    "health" => old.health(self, moment, Who(*first), other),
                    "wear" => programs.handled(self, moment, Handled::Worn, What(*first), other?),
                    "remove" => {
                        programs.handled(self, moment, Handled::Removed, What(*first), other?)
                    }
                    "get" => programs.handled(self, moment, Handled::Taken, What(*first), other?),
                    "drop" => {
                        programs.handled(self, moment, Handled::Dropped, What(*first), other?)
                    }
                    "weather2" => programs.weather(self, moment, Who(*first), *second),
                    "weather" => old.weather(self, moment, Who(*first), *second as i32),
                    _ => panic!("{name}?"),
                }
            }
            Fire::Three(name, first, second, third) => match *name {
                "give2" => programs.give(self, moment, Who(*first), Who(*second), What(*third)),
                "give" => old.give(self, moment, Who(*first), Who(*second), What(*third)),
                "bribe" => old.bribe(self, moment, Who(*first), Who(*second), *third as i32),
                "spell" => old.spell(self, moment, Who(*first), Who(*second), *third as i32, None),
                _ => panic!("{name}?"),
            },
            Fire::Said(name, who, said) => {
                let who = self.there(*who)?;
                match *name {
                    "speech2" => programs.speech(self, moment, who, said.as_bytes()),
                    "rspeech" => programs.speech_in_room(self, moment, who, said.as_bytes()),
                    "speech" => old.speech(self, moment, who, said.as_bytes()),
                    _ => panic!("{name}?"),
                }
            }
            Fire::Typed(name, who, word, argument) => {
                let words = Words {
                    word: word.clone().into_bytes(),
                    argument: argument.as_bytes(),
                };
                let audience = match *name {
                    "command" => Audience::Monsters,
                    "ocommand" => Audience::Items,
                    "rcommand" => Audience::Room,
                    _ => panic!("{name}?"),
                };
                let mut hearing = Hearing {
                    host: self,
                    moment,
                    who: Who(*who),
                };
                let answer = commands::answer(&mut hearing, audience, &words);
                return Some(answer.map_or(0, |(_, answer)| answer.into()));
            }
            Fire::Act {
                mob,
                actor,
                item,
                target,
                text,
            } => {
                let number: i64 = target[1..].parse().unwrap();
                let target = match &target[..1] {
                    "c" => self.there(number).map(old::Target::Character),
                    _ => Some(What(number))
                        .filter(|item| self.holds(*item))
                        .map(old::Target::Item),
                };
                let act = Act {
                    text: text.clone().into_bytes(),
                    actor: self.there(*actor),
                    item: Some(What(*item)).filter(|item| self.holds(*item)),
                    target,
                };
                old.saw(self, moment, Who(*mob), act);
            }
            Fire::All(name) => match *name {
                "orandom" => {
                    for item in self.thing(Id::World).list("items").to_vec() {
                        if self.holds(What(item)) {
                            programs.random_of_item(self, moment, What(item), self.tick());
                        }
                    }
                }
                "rrandom" => {
                    let rooms: Vec<i64> = self.tables.rooms.keys().copied().collect();
                    for room in rooms {
                        programs.random_of_room(self, moment, Where(room), self.tick());
                    }
                }
                _ => panic!("{name}?"),
            },
        }
        None
    }

    /// Which of the rounds this is, for programs that run in some of them only.
    fn tick(&self) -> i64 {
        self.pulse / PULSES_OF_A_ROUND
    }

    fn of_zone(&mut self, moment: &mut Moment, what: OfZone, who: Who) -> i64 {
        self.zone = self.room(self.place(who)).map(|room| self.zone_of(room));
        let result = self.programs.zone(self, moment, what, who);
        result.unwrap_or(0)
    }

    fn happen(&mut self, moment: &mut Moment, event: &Event) {
        if let Event::Fire(fire) = event {
            self.reached.nested += 1;
            self.fire(moment, fire);
        }
        self.others_changed();
    }

    fn names_of_character(what: CharacterText) -> &'static str {
        match what {
            CharacterText::Name => "name",
            CharacterText::NameInShape => "inshape",
            CharacterText::Short => "short",
            CharacterText::Title => "title",
            CharacterText::Description => "desc",
            CharacterText::Long => "long",
        }
    }
}

/// The field of a number that a program can set, or one that follows from others.
fn field(what: CharacterNumber) -> Result<&'static str, &'static str> {
    Ok(match what {
        CharacterNumber::Number => "virt",
        CharacterNumber::Behaviour => "act",
        CharacterNumber::Settings => "flags",
        CharacterNumber::Affections => "aff",
        CharacterNumber::MoreAffections => "aff2",
        CharacterNumber::Hit => "hit",
        CharacterNumber::Mana => "mana",
        CharacterNumber::Experience => "exp",
        CharacterNumber::Home => "home",
        CharacterNumber::Gold => "gold",
        CharacterNumber::Alignment => "align",
        CharacterNumber::Class => "class",
        CharacterNumber::Position => "pos",
        CharacterNumber::Sex => "sex",
        CharacterNumber::Trust => "trust",
        CharacterNumber::State => "mpstate",
        CharacterNumber::Quest => "qnum",
        CharacterNumber::Level => return Err("level"),
        CharacterNumber::MostHit => return Err("maxhit"),
        CharacterNumber::MostMana => return Err("maxmana"),
        CharacterNumber::Clan => return Err("clan"),
    })
}

fn field_of_item(what: ItemNumber) -> String {
    match what {
        ItemNumber::Number => "virt".into(),
        ItemNumber::Wear => "wear".into(),
        ItemNumber::Extra => "extra".into(),
        ItemNumber::Type => "type".into(),
        ItemNumber::Value(place) => format!("value{place}"),
        ItemNumber::Tick => "tick".into(),
    }
}

fn text_of_item(what: ItemText) -> &'static str {
    match what {
        ItemText::Name => "name",
        ItemText::Short => "short",
        ItemText::Description => "desc",
    }
}

/// `IS_PC`
fn is_player(who: &Thing) -> bool {
    let act = who.number("act");
    act & IS_MONSTER == 0 || act & IS_IN_SHAPE != 0
}

fn zero(who: Option<Who>) -> i64 {
    who.map_or(0, |who| who.0)
}

impl Chances for Host<'_> {
    fn random(&mut self) -> &mut impl Random {
        self
    }
}

impl Random for Host<'_> {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.call(&format!("number {from} {to}")) as i32
    }

    fn dice(&mut self, count: i32, sides: i32) -> i32 {
        self.call(&format!("dice {count} {sides}")) as i32
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("no program draws from this one")
    }
}

/// Those around somebody who hear a command, for `game::commands`.
struct Hearing<'h, 'a> {
    host: &'h mut Host<'a>,
    moment: &'h mut Moment,
    who: Who,
}

#[derive(Clone, Copy, PartialEq)]
enum List {
    Room(i64),
    People(i64),
    Floor(i64),
    /// By `who`.
    Carried,
    Worn(usize),
}

impl Hearers for Hearing<'_, '_> {
    type Owner = Owner<Who, What, Where>;
    type List = List;

    fn speaker(&self) -> Option<Speaker> {
        self.host.holds(self.who).then(|| Speaker {
            player: is_player(self.host.who(self.who)),
            somewhere: self.host.place(self.who) >= 0,
        })
    }

    fn lists(&self, holder: Holder) -> Vec<List> {
        let room = self.host.place(self.who);
        match holder {
            Holder::Room => vec![List::Room(room)],
            Holder::Monsters => vec![List::People(room)],
            Holder::Floor => vec![List::Floor(room)],
            Holder::Carried => vec![List::Carried],
            Holder::Worn => (0..PLACES_TO_WEAR).map(List::Worn).collect(),
        }
    }

    fn members(&self, list: List) -> Vec<Self::Owner> {
        let items = |items: Vec<What>| items.into_iter().map(Owner::Item).collect();
        match list {
            List::Room(room) => vec![Owner::Room(Where(room))],
            List::People(room) => {
                let people = self.host.people_in(Where(room)).into_iter();
                people.map(Owner::Character).collect()
            }
            List::Floor(room) => items(self.host.floor_of(Where(room))),
            List::Carried => items(self.host.carried(self.who)),
            List::Worn(at) => items(self.host.worn_at(self.who, at).into_iter().collect()),
        }
    }

    fn list_of(&self, owner: Self::Owner) -> Option<List> {
        match owner {
            Owner::Room(room) => Some(List::Room(room.0)),
            Owner::Character(who) => {
                let is_there = self.host.holds(who);
                is_there.then(|| List::People(self.host.place(who)))
            }
            Owner::Item(item) => {
                if !self.host.holds(item) {
                    return None;
                }
                let room = self.host.what(item).number("room");
                let mine = [List::Carried].into_iter();
                let mine = mine.chain((0..PLACES_TO_WEAR).map(List::Worn));
                [List::Floor(room)]
                    .into_iter()
                    .filter(|_| room >= 0)
                    .chain(mine)
                    .find(|list| self.members(*list).contains(&owner))
            }
        }
    }

    fn program(&mut self, owner: Self::Owner, words: &Words) -> Option<i64> {
        let programs = self.host.programs;
        programs.command(self.host, self.moment, owner, self.who, words)
    }
}

impl Holds<Who> for Host<'_> {
    fn holds(&self, who: Who) -> bool {
        match &self.lives {
            Some(lives) => lives.there(who),
            None => self.now.contains_key(&Id::Character(who.0)),
        }
    }
}

impl Holds<What> for Host<'_> {
    fn holds(&self, item: What) -> bool {
        match &self.lives {
            Some(lives) => lives.kept(item),
            None => self.now.contains_key(&Id::Item(item.0)),
        }
    }
}

/// Somebody whose death the server tells the programs of. Nobody strikes them for it in these
/// scenes, so they have hit points like everybody else, and what others make them do they do, as in
/// the C++ server. In the game they are dead: [`Host::walk`].
pub struct Fallen(Who);

impl Deaths<Who> for Host<'_> {
    type Death = Fallen;

    fn who_died(&self, death: &Fallen) -> Who {
        death.0
    }

    fn is_dead(&self, who: Who) -> bool {
        self.lives.as_ref().is_some_and(|lives| lives.dead(who))
    }
}

impl World for Host<'_> {
    type Character = Who;
    type Item = What;
    type Room = Where;
    /// The place in the server's table.
    type ItemKind = usize;

    fn number_of(&self, who: Here<Who>, what: CharacterNumber) -> i64 {
        let who = who.id();
        match field(what) {
            Ok(name) => self.who(who).number(name),
            Err(name) => self.follows(Id::Character(who.0), name),
        }
    }

    fn monster_with_script(&self, who: Here<Who>) -> Option<number::MonsterNumber> {
        let number = self.number_of(who, CharacterNumber::Number);
        Some(number::MonsterNumber(number as i32))
    }

    fn text_of(&self, who: Here<Who>, what: CharacterText) -> &[u8] {
        let who = who.id();
        self.who(who).text(Self::names_of_character(what))
    }

    fn is(&self, who: Here<Who>, what: Being) -> bool {
        let who = who.id();
        let thing = self.who(who);
        match what {
            Being::Monster => thing.number("act") & IS_MONSTER != 0,
            Being::Player => is_player(thing),
            Being::Awake => {
                thing.number("pos") > SLEEPING && thing.number("aff") & IS_PARALYSED == 0
            }
            Being::Charmed => thing.number("aff") & IS_CHARMED != 0,
            Being::Hunting => thing.number("hunting") != 0,
        }
    }

    fn place_of(&self, who: Here<Who>) -> i64 {
        self.place(who.id())
    }

    fn enemy_of(&self, who: Here<Who>) -> Option<Who> {
        let who = who.id();
        self.who(who).other("fighting").map(Who)
    }

    fn leader_of(&self, who: Here<Who>) -> Option<Who> {
        let who = who.id();
        self.who(who).other("master").map(Who)
    }

    fn followers_of(&self, who: Here<Who>) -> Vec<Who> {
        let who = who.id();
        self.who(who)
            .list("followers")
            .iter()
            .copied()
            .map(Who)
            .collect()
    }

    fn carried_by(&self, who: Here<Who>) -> Vec<What> {
        self.carried(who.id())
    }

    fn worn_by(&self, who: Here<Who>, place: usize) -> Option<What> {
        self.worn_at(who.id(), place)
    }

    fn rank_of(&self, who: Here<Who>) -> i64 {
        let who = who.id();
        // The driver has who asks as well, which changes nothing.
        self.skip_pure();
        let line = self.trace.borrow().peek().to_owned();
        let asks = line.split(' ').nth(2).unwrap_or("nobody").to_owned();
        self.ask(&format!("which_number_mobile {asks} {}", who.0))
    }

    fn can_see(&self, who: Here<Who>, whom: Here<Who>) -> bool {
        let (who, whom) = (who.id(), whom.id());
        self.ask(&format!("CAN_SEE {} {}", who.0, whom.0)) != 0
    }

    fn can_see_item(&self, who: Here<Who>, item: Here<What>) -> bool {
        let (who, item) = (who.id(), item.id());
        self.ask(&format!("CAN_SEE_OBJ {} {}", who.0, item.0)) != 0
    }

    fn number_of_item(&self, item: Here<What>, what: ItemNumber) -> i64 {
        self.what(item.id()).number(&field_of_item(what))
    }

    fn text_of_item(&self, item: Here<What>, what: ItemText) -> &[u8] {
        self.what(item.id()).text(text_of_item(what))
    }

    fn carrier_of(&self, item: Here<What>) -> Option<Who> {
        self.what(item.id()).other("by").map(Who)
    }

    fn wearer_of(&self, item: Here<What>) -> Option<Who> {
        self.what(item.id()).other("on").map(Who)
    }

    fn container_of(&self, item: Here<What>) -> Option<What> {
        self.what(item.id()).other("in").map(What)
    }

    fn place_of_item(&self, item: Here<What>) -> i64 {
        self.what(item.id()).number("room")
    }

    fn holder_of(&self, item: Here<What>) -> Option<Who> {
        let item = item.id();
        self.ask_who(&format!("char_holding {}", item.0))
    }

    fn rank_of_item(&self, item: Here<What>) -> i64 {
        let item = item.id();
        let names = self.what(item).text("name");
        let items = self.thing(Id::World).list("items").iter().map(|&id| {
            let other = What(id);
            (other, self.what(other).text("name"))
        });
        i64::from(unseen::number_among_items(item, names, items))
    }

    fn item_with_script(&self, item: Here<What>) -> Option<number::ItemNumber> {
        self.kind_of(item)?;
        let number = self.number_of_item(item, ItemNumber::Number);
        Some(number::ItemNumber(number as i32))
    }

    fn kind_of(&self, item: Here<What>) -> Option<usize> {
        usize::try_from(self.what(item.id()).number("nr")).ok()
    }

    fn kind_with_number(&self, number: i32) -> Option<usize> {
        self.tables
            .items
            .iter()
            .position(|(other, _)| *other == i64::from(number))
    }

    fn kind_named(&self, name: &[u8]) -> Option<usize> {
        self.tables
            .items
            .iter()
            .position(|(_, names)| is_named(name, names))
    }

    fn room(&self, number: i64) -> Option<Where> {
        self.tables
            .rooms
            .contains_key(&number)
            .then_some(Where(number))
    }

    fn number_of_room(&self, room: Where) -> i64 {
        room.0
    }

    fn room_with_script(&self, room: Where) -> Option<RoomNumber> {
        // The small world has the same rooms throughout a history.
        Some(RoomNumber(room.0))
    }

    fn zone_of(&self, room: Where) -> ZoneNumber {
        ZoneNumber(self.tables.rooms[&room.0].zone)
    }

    fn name_of_room(&self, room: Where) -> &[u8] {
        let watched = self.now.get(&Id::Room(room.0));
        watched.map_or(&self.tables.rooms[&room.0].name, |room| room.text("name"))
    }

    fn flags_of_room(&self, room: Where) -> i64 {
        let watched = self.now.get(&Id::Room(room.0));
        watched.map_or(self.tables.rooms[&room.0].flags, |room| {
            room.number("flags")
        })
    }

    fn exit(&self, room: Where, direction: usize) -> Option<i64> {
        match self.now.get(&Id::Room(room.0)) {
            Some(room) => room.pair("exits", direction),
            None => self.tables.rooms[&room.0].exits.get(&direction).copied(),
        }
    }

    fn people_in(&self, room: Where) -> Vec<Who> {
        // Nobody has come into a room that the driver does not watch.
        let watched = self.now.get(&Id::Room(room.0));
        let people = watched.map_or(&[][..], |room| room.list("people"));
        people.iter().copied().map(Who).collect()
    }

    fn floor_of(&self, room: Where) -> Vec<What> {
        let watched = self.now.get(&Id::Room(room.0));
        let floor = watched.map_or(&[][..], |room| room.list("contents"));
        floor.iter().copied().map(What).collect()
    }

    fn everybody(&self) -> Vec<Who> {
        let everybody = self.thing(Id::World).list("characters").iter();
        everybody.copied().map(Who).collect()
    }

    fn find(&self, name: &[u8]) -> Option<Who> {
        self.ask_who(&format!("get_char {}", Hex(name)))
    }

    fn find_in_room(&self, name: &[u8], room: i64) -> Option<Who> {
        self.ask_who(&format!("get_char_room {room} {}", Hex(name)))
    }

    fn find_item(&self, name: &[u8]) -> Option<What> {
        self.ask_what(&format!("get_obj {}", Hex(name)))
    }

    fn find_item_for(&self, who: Here<Who>, name: &[u8]) -> Option<What> {
        self.ask_what(&format!("get_obj_vis {} {}", who.id().0, Hex(name)))
    }

    fn find_item_in(&self, pile: Pile<Here<Who>, Where>, name: &[u8]) -> Option<What> {
        let pile = match pile {
            Pile::Carried(who) => self.carried_by(who),
            Pile::Floor(room) => self.floor_of(room),
        };
        let first = pile.first().map_or(0, |item| item.0);
        self.ask_what(&format!("get_obj_in_list {first} {}", Hex(name)))
    }

    fn variables(&self, of: OwnerHere<Self>) -> &VariablesIn<Self> {
        &self.thing(id_of(of)).memory
    }

    fn set_variable(&mut self, of: OwnerHere<Self>, name: &[u8], value: ValueIn<Self>) {
        self.thing_mut(id_of(of)).memory.set(name, value);
    }

    /// Those that are not in what is handed over stay.
    fn put_flags(&mut self, who: Here<Who>, flags: CharacterFlags) {
        let (what, bits) = match flags {
            CharacterFlags::Behaviour(habits) => {
                let now = MonsterFlags(self.number_of(who, CharacterNumber::Behaviour) as u64);
                let owned = Habits::split(now).1;
                (
                    CharacterNumber::Behaviour,
                    MonsterFlags::from(habits).0 | owned.0,
                )
            }
            CharacterFlags::Settings(flags) => (CharacterNumber::Settings, flags.0),
            CharacterFlags::Affections(flags) => {
                let now = AffectFlags(self.number_of(who, CharacterNumber::Affections) as u64);
                let owned = Unbound::split(Flags::affected(now)).1;
                let flags = Flags::from(flags).affected;
                (CharacterNumber::Affections, flags.0 | owned.0)
            }
            CharacterFlags::MoreAffections(flags) => (CharacterNumber::MoreAffections, flags.0),
        };
        self.set_number_of(who.id(), what, bits as i64);
    }

    /// With them they get up, unless they cannot move: `update_pos`. Nobody rides here.
    fn give_hit_points(&mut self, who: Here<Who>, asked: i64) {
        let most = self.number_of(who, CharacterNumber::MostHit) as i32;
        let points = Living::nearest(asked, most);
        self.set_number_of(who.id(), CharacterNumber::Hit, points.points().into());
        let thing = self.who(who.id());
        if thing.number("pos") <= STUNNED && thing.number("aff") & IS_PARALYSED == 0 {
            self.stand_up(who);
        }
    }

    fn put_mana(&mut self, who: Here<Who>, mana: i16) {
        self.set_number_of(who.id(), CharacterNumber::Mana, mana.into());
    }

    fn lose_experience(&mut self, who: Here<Who>, to: i64) {
        let now = self.number_of(who, CharacterNumber::Experience);
        let left = experience::robbed(now, to);
        self.set_number_of(who.id(), CharacterNumber::Experience, left);
    }

    fn put_home(&mut self, who: Here<Who>, room: i32) {
        self.set_number_of(who.id(), CharacterNumber::Home, room.into());
    }

    fn stand_up(&mut self, who: Here<Who>) {
        self.set_number_of(who.id(), CharacterNumber::Position, STANDING);
    }

    fn rises(&mut self, death: &Fallen) {
        self.set_number_of(death.0, CharacterNumber::Position, STANDING);
    }

    fn heap_of_gold(&mut self, who: Here<Who>, amount: i32) -> Option<What> {
        let item = self.call(&format!("create_money {amount}"));
        let item = self.hand_over(item, who.id());
        let left = self.number_of(who, CharacterNumber::Gold) as i32;
        let left = left.wrapping_sub(amount);
        self.set_number_of(who.id(), CharacterNumber::Gold, left.into());
        item
    }

    fn put_flags_of_item(&mut self, item: Here<What>, which: ItemFlags, flags: i64) {
        let item = item.id();
        let what = match which {
            ItemFlags::Wear => ItemNumber::Wear,
            ItemFlags::Extra => ItemNumber::Extra,
        };
        let thing = self.thing_mut(Id::Item(item.0));
        thing.set_number(&field_of_item(what), flags);
    }

    fn put_flags_of_room(&mut self, room: Where, flags: i64) {
        self.thing_mut(Id::Room(room.0)).set_number("flags", flags);
    }

    fn lead_exit(&mut self, room: Where, direction: usize, to: i64) {
        let thing = self.thing_mut(Id::Room(room.0));
        thing.set_pair("exits", direction, to);
    }

    fn describe(&mut self, who: Here<Who>, what: Description, text: &[u8]) {
        let who = who.id();
        let what = match what {
            Description::Name => CharacterText::Name,
            Description::Short => CharacterText::Short,
            Description::Long => CharacterText::Long,
            Description::Close => CharacterText::Description,
        };
        let thing = self.thing_mut(Id::Character(who.0));
        thing.set_text(Self::names_of_character(what), text);
        // Only a monster gets a name, and that is in no other shape.
        if what == CharacterText::Name {
            thing.set_text("inshape", text);
        }
    }

    fn describe_item(&mut self, item: Here<What>, what: ItemText, text: &[u8]) {
        let item = item.id();
        let thing = self.thing_mut(Id::Item(item.0));
        thing.set_text(text_of_item(what), text);
    }

    fn name_room(&mut self, room: Where, name: &[u8]) {
        self.thing_mut(Id::Room(room.0)).set_text("name", name);
    }

    fn command(&mut self, who: ActingIn<Self>, line: &[u8]) {
        let (who, moment) = match who {
            Acting::Lives(who) => who.begins(),
            Acting::Dies(who) => who.begins(),
        };
        self.skip_pure();
        let programs = self.programs;
        let command = game::program::CommandLine::Plain(line);
        let Some(_level) = programs.room_for_a_command(self, &command) else {
            return;
        };
        self.expect(&command_call(who, line));
        self.reached.calls += 1;
        self.reached.lines.push(line.to_vec());
        self.commands += 1;
        let (now, history) = (self.commands, self.history);
        for request in history {
            if let Request::When(command, event) = request
                && *command == now
            {
                self.happen(moment, event);
            }
        }
        self.expect(":");
    }

    fn move_to(&mut self, who: Here<Who>, room: i64) {
        let who = who.id();
        self.watches_a_room();
        self.call(&format!("char_from_room {}", who.0));
        self.watches_a_room();
        self.call(&format!("char_to_room {} {room}", who.0));
    }

    fn tell(&mut self, who: Here<Who>, text: &[u8]) {
        self.call(&format!("cprintf {} {}", who.id().0, Hex(text)));
    }

    fn tell_room(&mut self, room: i32, text: &[u8], but: [Option<Here<Who>>; 2]) {
        let [one, other] = but.map(|who| zero(who.map(Here::id)));
        self.call(&format!("send_to_room {room} {one} {other} {}", Hex(text)));
    }

    fn load_item(&mut self, kind: usize, onto: Here<Who>) -> Option<What> {
        let onto = onto.id();
        let item = self.call(&format!("make_object {kind} 1"));
        self.hand_over(item, onto)
    }

    fn hunt(&mut self, who: Here<Who>, prey: Here<Who>) {
        let (who, prey) = (who.id(), prey.id());
        self.call(&format!("SetHunting {} {}", who.0, prey.0));
        self.keep_hunting(who);
    }

    fn walk_to_item(&mut self, who: Here<Who>, item: Here<What>) {
        let (who, item) = (who.id(), item.id());
        let from = self.place(who);
        self.on_the_way(who, &format!("path_to_obj {from} {} {HOW_FAR}", item.0));
    }

    fn walk_to_room(&mut self, who: Here<Who>, room: i64) {
        let who = who.id();
        let from = self.place(who);
        self.on_the_way(who, &format!("path_to_room {from} {room} {HOW_FAR}"));
    }

    fn stop_hunting(&mut self, who: Here<Who>) {
        let who = who.id();
        let hunts = self.who(who).number("hunting");
        self.call(&format!("path_kill {hunts}"));
        let thing = self.thing_mut(Id::Character(who.0));
        thing.set_number("hunting", 0);
        thing.set_number("persist", 0);
    }

    fn forgive(&mut self, who: Here<Who>) {
        self.call(&format!("DeleteHatreds {}", who.id().0));
    }

    fn stop_fighting(&mut self, who: Here<Who>) {
        self.call(&format!("stop_fighting {}", who.id().0));
    }

    fn stop_opponents(&mut self, who: Here<Who>) {
        let who = who.id();
        let room = self.place(who);
        self.call(&format!("stop_opponents {} {room}", who.0));
    }

    fn wait(&mut self, who: Here<Who>, pulses: i64) {
        self.call(&format!("wait {} {pulses}", who.id().0));
    }

    fn time(&self) -> Time {
        self.time
    }

    fn keep_seen(&mut self, who: Here<Who>, act: ActIn<Self>) {
        self.seen.insert(who.id(), act);
    }

    fn take_seen(&mut self, who: Here<Who>) -> Option<ActIn<Self>> {
        self.seen.remove(&who.id())
    }

    fn log(&mut self, from: &From<Self>, entry: Entry) {
        self.skip_pure();
        // The C++ trace has the new program's first command. Rust actually
        // tried it and refused the actor. Leave that marker out of the walk.
        if self.mode == Mode::Walk
            && let Some((owner, marker)) = &self.unasked
            && from.actor == Some(*owner)
            && self.is_dead(*owner)
            && matches!(entry, Entry::Wrong(Wrong::Nobody))
            && self.trace.borrow().peek() == marker.as_str()
        {
            panic::resume_unwind(Box::new(DifferentCommand));
        }
        let mut from_whom = String::new();
        if from.function.is_some() {
            if let Some(who) = from.actor {
                from_whom += &format!(" [Mob #{}]", self.who(who).number("virt"));
            }
            match from.origin {
                Some(Origin::Owner(Owner::Room(room))) => {
                    from_whom += &format!(" [Room #{}]", room.0)
                }
                Some(Origin::Owner(Owner::Item(item))) if self.holds(item) => {
                    from_whom += &format!(" [Obj #{}]", self.what(item).number("virt"));
                }
                _ => {}
            }
            if let Some(zone) = self.zone {
                let name = &self.tables.zones[zone.0 as usize].1;
                from_whom += &format!(" [Zone {}]", String::from_utf8_lossy(name));
            }
        }
        match entry {
            Entry::Said(text) if from.function.is_some() => self.reached.said.push(text.to_vec()),
            // The interpreter's announcements are compared below even if the script never runs.
            Entry::Said(_) => {}
            _ => self.reached.complaints.push(from.line),
        }
        let mut trace = self.trace.borrow_mut();
        let lines = trace.lines[trace.at..].iter();
        let lines: Vec<String> = lines
            .map_while(|line| line.strip_prefix("log "))
            .map(|hex| String::from_utf8_lossy(&from_hex(hex)).into_owned())
            .collect();
        let log = Log {
            lines: &lines,
            whose: &from_whom,
        };
        let (count, what) = match entry {
            Entry::Said(text) => {
                let text = String::from_utf8_lossy(text).into_owned();
                (log.said(&text), text)
            }
            Entry::Wrong(wrong) => (log.complains(wrong), format!("{wrong:?}")),
            Entry::Old(wrong) => (log.complains_of_old(wrong), format!("{wrong:?}")),
        };
        match count {
            Some(count) => trace.at += count,
            None => trace.fail(&format!("log {what}{from_whom}, not {lines:?}")),
        }
    }
}

fn id_of(of: OwnerHere<Host>) -> Id {
    match of {
        Owner::Character(who) => Id::Character(who.id().0),
        Owner::Item(item) => Id::Item(item.id().0),
        Owner::Room(room) => Id::Room(room.0),
    }
}

impl Host<'_> {
    fn hand_over(&mut self, item: i64, onto: Who) -> Option<What> {
        if item == 0 {
            return None;
        }
        self.call(&format!("obj_to_char {item} {}", onto.0));
        Some(What(item))
    }

    /// The server looks for them for so long.
    fn keep_hunting(&mut self, who: Who) {
        const LONG: i64 = 250;
        self.thing_mut(Id::Character(who.0))
            .set_number("persist", LONG);
    }

    fn on_the_way(&mut self, who: Who, call: &str) {
        let found = self.call(call);
        self.thing_mut(Id::Character(who.0))
            .set_number("hunting", found);
        self.keep_hunting(who);
    }
}
