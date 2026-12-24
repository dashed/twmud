//! Lets `spock test` drive programs that run inside each other: the driver for the tests in
//! spec/programs.spock.
//!
//! With `--cpp` the C++ server runs them (`drive/programs.c`), with `--rust` `game::program`, which
//! has to do what the server does, call by call. `--remembers` is the Rust one in a game where
//! whoever has left still counts as there, which spock must notice.
//!
//! Neither stops in the middle of a program to be asked for its state. So a step becomes one more
//! line of the program whose turn it is, and all is played again from the beginning. Each program
//! that is not through ends with a line that shows whose it is and whom it is about. What this
//! program knows itself is only who came, who saw whom, and which programs wait for each other.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use conformance::programs::both::Both;
use conformance::programs::play::{Event, Fire, Known, Owner, Request, from_hex};
use serde_json::{Value, json};

/// Those of the model `driven`, and how deep its programs are.
const PEOPLE: [&str; 3] = ["guard", "thief", "rat"];
const RUNS: [&str; 3] = ["one", "two", "three"];
const DEEPEST: usize = 3;
/// How deep they are in the game.
const DEEPEST_THERE: usize = 40;

const ROOM: i64 = 3001;
/// The first is the herald, whose program everything else happens in, deep enough that [`DEEPEST`]
/// more can run in it. Anna is the second. She only speaks.
const ANNA: Known = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Language {
    New,
    Old,
}

#[derive(Clone)]
struct Program {
    /// The monsters of this kind have it.
    kind: i64,
    language: Language,
    /// What starts it, a word that somebody says or that is seen.
    trigger: &'static str,
    body: Vec<String>,
}

#[derive(Clone, Default)]
struct Game {
    /// Who came, in this order: their number in the history is the place, after the first two.
    came: Vec<(String, i64)>,
    programs: Vec<Program>,
    /// Those that run: what spock calls them, and their places in `programs`. It is the turn of
    /// the last one.
    running: Vec<(String, usize)>,
    /// The program for what somebody saw last. It is only started once.
    seen: BTreeMap<String, usize>,
    history: Vec<Request>,
    /// How many commands were given until now.
    commands: usize,
    /// What the last step was to say or tell, and in which way.
    last: Option<Mark>,
}

#[derive(Clone, Copy)]
enum Mark {
    Said(usize),
    Told(usize),
}

/// What a server did, from its trace.
#[derive(Default)]
struct Seen {
    /// Who gave a command, by its text.
    commands: BTreeMap<String, Known>,
    /// Whom a text went to, or whom the older language named in a command.
    told: BTreeMap<String, Known>,
    gone: BTreeSet<Known>,
}

impl Seen {
    fn read(trace: &[String]) -> Seen {
        let mut seen = Seen::default();
        let mut named = None;
        for line in trace {
            let words: Vec<&str> = line.split(' ').collect();
            let number = |word: &str| word.parse::<Known>().unwrap();
            let text = |hex: &str| String::from_utf8(from_hex(hex)).unwrap();
            match words[..] {
                ["!", "gone", "c", who] => {
                    seen.gone.insert(number(who));
                }
                // Of Anna, the only player, it is asked for `$r`, which no program here uses.
                ["?", "CAN_SEE", _, whom] => {
                    named = Some(number(whom)).filter(|whom| *whom != ANNA).or(named);
                }
                ["?", "cprintf", who, hex] => {
                    seen.told.insert(text(hex), number(who));
                }
                ["?", "command", who, _, hex] => {
                    let line = text(hex);
                    let mark = line.split(' ').nth(1).unwrap_or_default().to_owned();
                    if let Some(whom) = named.take() {
                        seen.told.insert(mark.clone(), whom);
                    }
                    seen.commands.insert(mark, number(who));
                }
                _ => {}
            }
        }
        seen
    }
}

/// The kind of monster that somebody is, if they ever came.
fn kind_of(game: &Game, name: &str) -> Option<i64> {
    let mut came = game.came.iter();
    came.find(|(other, _)| other == name).map(|(_, kind)| *kind)
}

/// A word that is no part of another one.
fn word(place: usize) -> String {
    format!("w{place}x")
}

impl Program {
    /// The line that says `mark`.
    fn says(&self, mark: &str) -> String {
        match self.language {
            Language::New => format!(" [\n  say {mark}\n ]\n"),
            Language::Old => format!("say {mark}\n"),
        }
    }

    /// The line that shows whom it is about, with `mark`.
    fn tells(&self, mark: &str) -> String {
        match self.language {
            Language::New => format!(" SendToChar(\"{mark}\", who)\n"),
            Language::Old => format!("say {mark} $n\n"),
        }
    }
}

impl Game {
    /// Their number, if they ever came.
    fn number(&self, name: &str) -> Option<Known> {
        let place = self.came.iter().position(|(other, _)| other == name)?;
        Some(place as Known + ANNA + 1)
    }

    fn name(&self, number: Known) -> &str {
        &self.came[(number - ANNA - 1) as usize].0
    }

    fn write(&mut self, kind: i64, language: Language, trigger: &'static str) -> usize {
        self.programs.push(Program {
            kind,
            language,
            trigger,
            body: Vec::new(),
        });
        self.programs.len() - 1
    }

    /// The program whose turn it is.
    fn top(&self) -> Option<usize> {
        self.running.last().map(|(_, place)| *place)
    }

    /// Something happens while the program whose turn it is gives a command. If none runs, the
    /// herald gives it.
    fn happens(&mut self, event: Event) {
        self.commands += 1;
        match self.top() {
            Some(top) => {
                let line = self.programs[top].says("something");
                self.programs[top].body.push(line);
            }
            None => self
                .history
                .push(Request::Fire(Fire::Said("speech2", ANNA, "herald".into()))),
        }
        self.history.insert(0, Request::When(self.commands, event));
    }

    /// Everything, with the lines that show what is so at the end.
    fn whole(&self, kinds: &[i64]) -> Vec<Request> {
        let mut texts: BTreeMap<i64, String> = BTreeMap::new();
        let mut all = Vec::new();
        for (place, program) in self.programs.iter().enumerate() {
            let mut body = program.body.concat();
            let runs = self.running.iter().any(|(_, other)| *other == place);
            if runs || self.seen.values().any(|waits| *waits == place) {
                if program.language == Language::New {
                    body += &program.says(&format!("p{place}"));
                }
                body +=
                    &program.tells(&format!("{}{place}", ["q", "p"][program.language as usize]));
            }
            let word = word(place);
            match program.language {
                Language::New => {
                    let text = texts.entry(program.kind).or_default();
                    *text += &format!(">{}({word}, me=$t, who=$n) {{\n{body}}}\n", program.trigger);
                }
                Language::Old => {
                    all.push(Request::Old(program.kind, program.trigger, word, body));
                }
            }
        }
        // The first program and each call of a function count.
        let calls = DEEPEST_THERE - DEEPEST - 2;
        let mut herald = ">speech_prog(herald, me=$t) {\n deep0()\n}\n".to_owned();
        for call in 0..calls {
            herald += &format!(">deep{call}() {{\n deep{}()\n}}\n", call + 1);
        }
        herald += &format!(">deep{calls}() {{\n [\n  say on\n ]\n}}\n");
        texts.insert(kinds[0], herald);
        all.extend(
            texts
                .into_iter()
                .map(|(kind, text)| Request::Program(Owner::Mob, kind, text)),
        );
        all.push(Request::Mob(kinds[0], ROOM));
        all.push(Request::Player {
            name: "anna",
            room: ROOM,
            sex: 2,
            level: 10,
        });
        all.extend(self.history.iter().cloned());
        for name in self.seen.keys() {
            all.push(Request::Fire(Fire::Who("acts", self.number(name).unwrap())));
        }
        all
    }

    /// The game after this step, if there is anything to try.
    fn after(&self, action: &str, args: &[&str], kinds: &[i64]) -> Option<Game> {
        let mut next = self.clone();
        next.last = None;
        let known = |name: &str| self.number(name);
        // Spock names the program that does it. Only the one whose turn it is can.
        let is_turn_of = |run: &str| self.running.last().is_some_and(|(top, _)| top == run);
        match (action, args) {
            ("come", [name]) => {
                if !self.running.is_empty() || known(name).is_some() {
                    return None;
                }
                let place = PEOPLE.iter().position(|other| other == name).unwrap();
                let kind = kinds[place + 1];
                next.came.push(((*name).into(), kind));
                next.history.push(Request::Mob(kind, ROOM));
            }
            ("see", [name, other]) => {
                let (m, p) = (known(name)?, known(other)?);
                if !self.running.is_empty() || m == p {
                    return None;
                }
                let waits = next.write(kind_of(self, name)?, Language::Old, "act_prog");
                next.seen.insert((*name).into(), waits);
                next.history.push(Request::Fire(Fire::Act {
                    mob: m,
                    actor: p,
                    item: 0,
                    target: "i0".into(),
                    text: word(waits),
                }));
            }
            ("begin", [run, language, owner, about]) if self.running.is_empty() => {
                next.start(run, language, (kind_of(self, owner)?, known(about)?))?;
            }
            ("start", [by, run, language, owner, about]) if is_turn_of(by) => {
                if self.running.iter().any(|(other, _)| other == run) {
                    return None;
                }
                next.start(run, language, (kind_of(self, owner)?, known(about)?))?;
            }
            ("act_on_it" | "act_on_nobody", [run, name, ..]) if self.running.is_empty() => {
                next.happens(Event::Fire(Fire::Who("acts", known(name)?)));
                let place = next.seen.remove(*name)?;
                next.running.push(((*run).into(), place));
            }
            ("say" | "tell", [run, _]) if is_turn_of(run) => {
                let top = self.top()?;
                let program = &mut next.programs[top];
                let mark = program.body.len();
                let line = if action == "say" {
                    program.says(&format!("s{top}x{mark}"))
                } else {
                    program.tells(&format!("t{top}x{mark}"))
                };
                let is_command = action == "say" || program.language == Language::Old;
                program.body.push(line);
                next.commands += usize::from(is_command);
                next.last = Some(if action == "say" {
                    Mark::Said(mark)
                } else {
                    Mark::Told(mark)
                });
            }
            ("leave", [run, name]) if is_turn_of(run) => {
                next.happens(Event::Gone(known(name)?));
            }
            ("replace", [run, name, other]) if is_turn_of(run) => {
                let p = known(name)?;
                if known(other).is_some() {
                    return None;
                }
                next.came.push(((*other).into(), kind_of(self, name)?));
                next.happens(Event::Again(p));
            }
            ("finish", [run]) if is_turn_of(run) => {
                next.running.pop()?;
            }
            (
                "begin" | "start" | "act_on_it" | "act_on_nobody" | "say" | "tell" | "leave"
                | "replace" | "finish",
                _,
            ) => {
                return None;
            }
            _ => panic!("no such step: {action}"),
        }
        Some(next)
    }

    /// `about` says the word that a program of monsters of this kind waits for.
    fn start(&mut self, run: &str, language: &str, (kind, about): (i64, Known)) -> Option<()> {
        let (language, how) = match language {
            "New" => (Language::New, "speech2"),
            _ => (Language::Old, "speech"),
        };
        if self.came[(about - ANNA - 1) as usize].1 == kind {
            return None; // of themselves, or of whoever was there before them
        }
        let place = self.write(kind, language, "speech_prog");
        self.happens(Event::Fire(Fire::Said(how, about, word(place))));
        self.running.push((run.into(), place));
        Some(())
    }

    /// Who the last step was about.
    fn deed(&self, seen: &Seen) -> Option<(&'static str, Known)> {
        let top = self.top()?;
        match self.last? {
            Mark::Said(mark) => {
                let who = seen.commands.get(&format!("s{top}x{mark}"))?;
                Some(("Said", *who))
            }
            Mark::Told(mark) => {
                let whom = seen.told.get(&format!("t{top}x{mark}"))?;
                Some(("Told", *whom))
            }
        }
    }

    /// Whether the server did the last step.
    fn took(&self, before: &Game, was: &Seen, action: &str, args: &[&str], seen: &Seen) -> bool {
        match action {
            "come" | "finish" => true,
            // It is only there to be found if somebody was there to see and to be seen.
            "see" => {
                let gone = |name| was.gone.contains(&before.number(name).unwrap());
                !gone(args[0]) && !gone(args[1])
            }
            "begin" | "start" | "act_on_it" | "act_on_nobody" => {
                let place = self.top().unwrap();
                let owner = match action {
                    "begin" => args[2],
                    "start" => args[3],
                    _ => args[1],
                };
                let runs = seen.commands.get(&format!("p{place}"));
                // Whom the monster saw is for the server to say.
                let about = seen.told.get(&format!("p{place}")).copied();
                let fits = match action {
                    "act_on_it" | "act_on_nobody" => {
                        about == args.get(2).and_then(|who| before.number(who))
                    }
                    _ => true,
                };
                runs.copied() == before.number(owner) && fits
            }
            // To whom is for the server to say.
            "say" | "tell" => {
                let deed = self.deed(seen).map(|(_, who)| who);
                deed.is_some() && deed == before.number(args[1])
            }
            "leave" | "replace" => {
                let p = self.number(args[1]).unwrap();
                seen.gone.contains(&p) && !was.gone.contains(&p)
            }
            _ => unreachable!(),
        }
    }

    fn state(&self, seen: &Seen) -> Value {
        let (gone, here): (Vec<Known>, Vec<Known>) = (0..self.came.len())
            .map(|place| place as Known + ANNA + 1)
            .partition(|number| seen.gone.contains(number));
        let names = |numbers: Vec<Known>| -> Vec<&str> {
            numbers
                .into_iter()
                .map(|number| self.name(number))
                .collect()
        };
        let whom = |found: Option<&Known>| found.map(|number| self.name(*number));
        let (mut old, mut owners, mut meant) = (Vec::new(), Vec::new(), Vec::new());
        let level = RUNS.map(|run| {
            let level = self.running.iter().position(|(other, _)| other == run);
            let place = level.map(|level| self.running[level].1);
            let owner = place.and_then(|place| seen.commands.get(&format!("p{place}")));
            let about = place.and_then(|place| {
                let first = seen.told.get(&format!("p{place}"));
                first.or_else(|| seen.told.get(&format!("q{place}")))
            });
            owners.extend(whom(owner).map(|name| (run, name)));
            meant.extend(whom(about).map(|name| (run, name)));
            if place.is_some_and(|place| self.programs[place].language == Language::Old) {
                old.push(run);
            }
            (run, level.map_or(0, |level| level + 1))
        });
        let (mut saw, mut sights) = (Vec::new(), Vec::new());
        for (name, place) in &self.seen {
            if seen.commands.contains_key(&format!("p{place}")) {
                saw.push(name);
                let whom = whom(seen.told.get(&format!("p{place}")));
                sights.extend(whom.map(|whom| (name, whom)));
            }
        }
        let last = match self.deed(seen) {
            Some((what, who)) => json!({what: self.name(who)}),
            None => json!("Nobody"),
        };
        json!({
            "here": names(here),
            "left": names(gone),
            "level": level,
            "old": old,
            "owner": owners,
            "about": meant,
            "depth": self.running.len(),
            "saw": saw,
            "seen": sights,
            "last": last,
        })
    }
}

enum Server {
    Cpp,
    Rust { remembers: bool },
}

impl Server {
    fn play(&self, both: &mut Both, history: &[Request]) -> Seen {
        let trace = match self {
            Server::Cpp => both.play(1, history),
            Server::Rust { remembers } => {
                let did = Rc::new(RefCell::new(Vec::new()));
                let notes = did.clone();
                // Where Rust does something else it ends, and what it did shows the difference.
                let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                    both.in_rust(1, history, |host| {
                        host.noting(notes).remembering_the_gone(*remembers).play()
                    })
                }));
                did.take()
            }
        };
        Seen::read(&trace)
    }
}

/// Monsters without programs, each of another kind and name.
fn plain_monsters(both: &Both) -> Vec<i64> {
    let has_programs = |number: &i64| {
        let mut all = both.texts.monsters.keys().chain(both.texts.old.keys());
        all.any(|other| i64::from(other.0) == *number)
    };
    let all = both.tables.monsters.iter().copied();
    let plain = all.filter(|number| *number >= 3000 && !has_programs(number));
    plain.take(PEOPLE.len() + 1).collect()
}

fn main() {
    let server = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => Server::Cpp,
        Some("--rust") => Server::Rust { remembers: false },
        Some("--remembers") => Server::Rust { remembers: true },
        _ => panic!("--cpp, --rust or --remembers"),
    };
    let mut both = Both::start();
    let kinds = plain_monsters(&both);
    let mut game = Game::default();
    let mut seen = Seen::default();
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => {
                game = Game::default();
                seen = Seen::default();
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                let args = request["args"].as_array().unwrap();
                let args: Vec<&str> = args.iter().map(|name| name.as_str().unwrap()).collect();
                let next = game.after(action, &args, &kinds).map(|next| {
                    let now = server.play(&mut both, &next.whole(&kinds));
                    (next, now)
                });
                match next {
                    Some((next, now)) if next.took(&game, &seen, action, &args, &now) => {
                        (game, seen) = (next, now);
                    }
                    _ => outcome = "refused",
                }
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        }
        println!(
            "{}",
            json!({"outcome": outcome, "state": game.state(&seen)})
        );
        std::io::stdout().flush().unwrap();
    }
}
