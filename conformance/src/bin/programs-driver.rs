//! Lets `spock test` drive programs that run inside each other: the driver for the tests in
//! spec/programs_driven.slow. The zone modes use the programs installed by the game,
//! as described in spec/zone_events.spock.
//!
//! With `--cpp` the C++ server runs them (`drive/programs.c`), with `--rust` `game::program`, which
//! has to do what the server does, call by call, but for what others do with somebody dying.
//! `--remembers` is the Rust one in a game where whoever has left still counts as there, which spock
//! must notice. What comes after that says which walks these are, and changes nothing.
//!
//! Neither stops in the middle of a program to be asked for its state. So a step becomes one more
//! line of the program whose turn it is, and all is played again from the beginning. Each program
//! that is not through ends with a line that shows whose it is and whom it is about. What this
//! program knows itself is only who came, who saw whom, who is dying, and which programs wait for
//! each other. That nobody kills or dies who has left, and that nobody dies twice, is up to the
//! game, and in Rust also that nobody else takes somebody dying out of it
//! (`World::extract_character`). So this program refuses those steps by itself.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use conformance::programs::both::Both;
use conformance::programs::play::{Event, Fire, Known, Owner, Request, from_hex};
use serde_json::{Value, json};

#[path = "programs-driver/zones.rs"]
mod zones;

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
    /// It is the turn of the last one.
    running: Vec<Running>,
    /// The program for what somebody saw last. It is only started once.
    seen: BTreeMap<String, usize>,
    history: Vec<Request>,
    /// How many commands were given until now.
    commands: usize,
    /// What the last step was to say or tell, and in which way.
    last: Option<Mark>,
}

#[derive(Clone)]
struct Running {
    /// What spock calls it.
    name: String,
    /// Its place in `programs`.
    place: usize,
    /// The command that brought it about.
    since: usize,
    /// Whose last words these are.
    dies: Option<Known>,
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

/// Everybody is of a kind of their own.
fn kind_for(name: &str, kinds: &[i64]) -> i64 {
    let place = PEOPLE.iter().position(|other| *other == name).unwrap();
    kinds[place + 1]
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
        self.running.last().map(|top| top.place)
    }

    /// Something happens while the program whose turn it is gives a command. If none runs, the
    /// herald gives it.
    fn happens(&mut self, event: Event) {
        self.commands += 1;
        match self.top() {
            Some(top) => {
                let line = self.programs[top].says(&self.last_command());
                self.programs[top].body.push(line);
            }
            None => self
                .history
                .push(Request::Fire(Fire::Said("speech2", ANNA, "herald".into()))),
        }
        self.history.insert(0, Request::When(self.commands, event));
    }

    /// What tells the last command from those of other programs. When its program has ended, the
    /// next command is another one's, and what was to happen happens there.
    fn last_command(&self) -> String {
        format!("e{}x", self.commands)
    }

    /// Everything, with the lines that show what is so at the end.
    fn whole(&self, kinds: &[i64]) -> Vec<Request> {
        let mut texts: BTreeMap<i64, String> = BTreeMap::new();
        let mut all = Vec::new();
        for (place, program) in self.programs.iter().enumerate() {
            let mut body = program.body.concat();
            let runs = self.running.iter().any(|other| other.place == place);
            if runs || self.seen.values().any(|waits| *waits == place) {
                if program.language == Language::New {
                    body += &program.says(&format!("p{place}"));
                }
                body +=
                    &program.tells(&format!("{}{place}", ["q", "p"][program.language as usize]));
            }
            let word = match program.trigger {
                "death_prog" => "101".into(), // always
                _ => word(place),
            };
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
    fn after(
        &self,
        server: &Server,
        seen: &Seen,
        action: &str,
        args: &[&str],
        kinds: &[i64],
    ) -> Option<Game> {
        let mut next = self.clone();
        next.last = None;
        let known = |name: &str| self.number(name);
        // Spock names the program that does it. Only the one whose turn it is can.
        let is_turn_of = |run: &str| self.running.last().is_some_and(|top| top.name == run);
        let dies_in = |who| self.running.iter().find(|one| one.dies == Some(who));
        let is_spared = matches!(server, Server::Rust { .. });
        let may_go = |run: &str, who| !is_spared || dies_in(who).is_none_or(|one| one.name == run);
        let is_there = |name: &str| known(name).filter(|who| !seen.gone.contains(who));
        match (action, args) {
            ("come", [name]) => {
                if !self.running.is_empty() || known(name).is_some() {
                    return None;
                }
                let kind = kind_for(name, kinds);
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
                next.start(run, language, known(owner)?, known(about)?)?;
            }
            ("begin_dying", [run, language, owner, about]) if self.running.is_empty() => {
                next.die(run, language, is_there(owner)?, is_there(about)?)?;
            }
            ("start" | "die", [by, run, language, owner, about]) if is_turn_of(by) => {
                if self.running.iter().any(|other| other.name == *run) {
                    return None;
                }
                match action {
                    "die" if dies_in(is_there(owner)?).is_some() => return None,
                    "die" => next.die(run, language, known(owner)?, is_there(about)?)?,
                    _ => next.start(run, language, known(owner)?, known(about)?)?,
                }
            }
            ("act_on_it" | "act_on_nobody", [run, name, ..]) if self.running.is_empty() => {
                next.happens(Event::Fire(Fire::Who("acts", known(name)?)));
                let place = next.seen.remove(*name)?;
                next.runs(run, place, None);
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
            ("leave", [run, name]) if is_turn_of(run) && may_go(run, known(name)?) => {
                next.happens(Event::Gone(known(name)?));
            }
            ("replace", [run, name, other])
                if is_turn_of(run) && may_go(run, known(name)?) && known(other).is_none() =>
            {
                let kind = kind_for(other, kinds);
                next.came.push(((*other).into(), kind));
                next.happens(Event::Instead(known(name)?, kind));
            }
            ("finish", [run]) if is_turn_of(run) => {
                // Whoever has died is still to be buried, unless they have left by themselves.
                let last = next.running.pop()?;
                let stays = |who| !seen.gone.contains(&who);
                if last.dies.is_some_and(stays) {
                    return None;
                }
            }
            // They leave as soon as their last words are said, before the command goes on that they
            // died of.
            ("bury", [run, name]) if is_turn_of(run) => {
                let last = next.running.pop()?;
                let who = last.dies.filter(|who| known(name) == Some(*who))?;
                let dies = |request: &Request| {
                    matches!(request, Request::When(at, Event::Fire(Fire::Two(_, one, _)))
                        if *at == last.since && *one == who)
                };
                let at = next.history.iter().position(dies)?;
                let gone = Request::When(last.since, Event::Gone(who));
                next.history.insert(at + 1, gone);
            }
            (
                "begin" | "begin_dying" | "start" | "die" | "act_on_it" | "act_on_nobody" | "say"
                | "tell" | "leave" | "replace" | "finish" | "bury",
                _,
            ) => {
                return None;
            }
            _ => panic!("no such step: {action}"),
        }
        Some(next)
    }

    /// `about` says the word that a program of `owner` waits for.
    fn start(&mut self, run: &str, language: &str, owner: Known, about: Known) -> Option<()> {
        let (language, how) = match language {
            "New" => (Language::New, "speech2"),
            _ => (Language::Old, "speech"),
        };
        if owner == about {
            return None;
        }
        let place = self.write(self.kind(owner), language, "speech_prog");
        self.happens(Event::Fire(Fire::Said(how, about, word(place))));
        self.runs(run, place, None);
        Some(())
    }

    /// `about` kills `owner`, who has a program for that. Everybody is of another kind and dies once.
    fn die(&mut self, run: &str, language: &str, owner: Known, about: Known) -> Option<()> {
        let (language, how) = match language {
            "New" => (Language::New, "death2"),
            _ => (Language::Old, "death"),
        };
        if owner == about {
            return None;
        }
        let place = self.write(self.kind(owner), language, "death_prog");
        self.happens(Event::Fire(Fire::Two(how, owner, about)));
        self.runs(run, place, Some(owner));
        Some(())
    }

    fn runs(&mut self, run: &str, place: usize, dies: Option<Known>) {
        self.running.push(Running {
            name: run.into(),
            place,
            since: self.commands,
            dies,
        });
    }

    fn kind(&self, who: Known) -> i64 {
        self.came[(who - ANNA - 1) as usize].1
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
        let is_by_command = matches!(action, "start" | "die" | "leave" | "replace");
        if is_by_command && !seen.commands.contains_key(&self.last_command()) {
            return false;
        }
        match action {
            "come" | "finish" => true,
            // It is only there to be found if somebody was there to see and to be seen.
            "see" => {
                let gone = |name| was.gone.contains(&before.number(name).unwrap());
                !gone(args[0]) && !gone(args[1])
            }
            "begin" | "begin_dying" | "start" | "die" | "act_on_it" | "act_on_nobody" => {
                let place = self.top().unwrap();
                let owner = match action {
                    "begin" | "begin_dying" => args[2],
                    "start" | "die" => args[3],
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
            "leave" | "replace" | "bury" => {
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
            let level = self.running.iter().position(|other| other.name == run);
            let place = level.map(|level| self.running[level].place);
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
        let dying = self.running.iter().filter_map(|one| {
            let who = one.dies.filter(|who| !seen.gone.contains(who))?;
            Some((&one.name, self.name(who)))
        });
        let dying: Vec<_> = dying.collect();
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
            "dying": dying,
            "last": last,
        })
    }
}

enum Server {
    Cpp,
    Rust { remembers: bool },
}

impl Server {
    fn play(&self, both: &mut Both, history: &[Request], unasked: Option<(Known, String)>) -> Seen {
        let trace = match self {
            Server::Cpp => both.play(1, history),
            Server::Rust { remembers } => {
                both.in_rust(1, history, |host| host.walk(*remembers, unasked))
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
    let all = both.tables.monsters.iter().map(|(number, _)| *number);
    let plain = all.filter(|number| *number >= 3000 && !has_programs(number));
    plain.take(PEOPLE.len() + 1).collect()
}

fn main() {
    let server = match std::env::args().nth(1).as_deref() {
        Some("--zones-cpp") => return zones::serve(Server::Cpp, false),
        Some("--zones-rust") => return zones::serve(Server::Rust { remembers: false }, false),
        Some("--zones-changed") => return zones::serve(Server::Rust { remembers: false }, true),
        Some("--cpp") => Server::Cpp,
        Some("--rust") => Server::Rust { remembers: false },
        Some("--remembers") => Server::Rust { remembers: true },
        _ => panic!("--cpp, --rust or --remembers"),
    };
    let program = std::env::var_os("PROGRAMS").expect("PROGRAMS is not set");
    let mut both = Both::start(program.as_ref());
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
                let next = game
                    .after(&server, &seen, action, &args, &kinds)
                    .map(|next| {
                        // A nested speech program of somebody dying has no authority
                        // to speak for them. The real command must refuse its first line.
                        let unasked = match (action, args.as_slice()) {
                            ("start", [_, _, "New", name, _]) => {
                                game.number(name).and_then(|who| {
                                    let dying = game.running.iter().any(|r| r.dies == Some(who));
                                    dying.then(|| (who, format!("say p{}", next.top().unwrap())))
                                })
                            }
                            _ => None,
                        };
                        let now = server.play(&mut both, &next.whole(&kinds), unasked);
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
