//! Lets `spock test` have effects and items come and go: the driver for the tests in
//! spec/flags.spock (with `--flags`) and spec/effects.spock (with `--lives`).
//!
//! With `--cpp` it asks the C++ server, through the program that `EFFECTS` names
//! (`drive/effects.c`), and with `--rust` a character of `game`. What is there and which flag is
//! seen it reads from them after each step. The other arguments are the Rust one with a mistake that
//! spock must notice.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use conformance::effects::rust::{Cast, Left, Rust, Step, Throws, Worn};
use conformance::effects::{Listed, Server, State};
use game::effects::change::{Change, Flags};
use game::effects::numbers::Numbers;
use game::effects::{EffectId, Effects};
use game::world::flags::{AffectFlags, MoreAffectFlags};
use game::world::live::CharacterId;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq)]
enum Mistake {
    None,
    /// Whoever goes takes the flag along, whoever else gives it.
    TakesItAlong,
    /// When something ends, all flags that are given are there again.
    BringsItBack,
    /// A login adds each effect to the numbers twice.
    CountsTwice,
    /// A timer asks whoever plays now.
    AsksWhoeverIsThere,
}

enum Side {
    Cpp(Box<Server>, State),
    Rust(Box<Rust>),
}

impl Side {
    fn new(mode: &str) -> Side {
        match mode {
            "--cpp" => {
                let program = std::env::var_os("EFFECTS").expect("EFFECTS is not set");
                Side::Cpp(Box::new(Server::new(program.as_ref())), State::default())
            }
            _ => Side::Rust(Box::new(Rust::new(Numbers::default(), Throws::of_no_use()))),
        }
    }

    fn take(&mut self, step: &Step) {
        match self {
            Side::Cpp(server, state) => {
                for request in step.to_string().lines() {
                    *state = server.ask(request);
                }
            }
            Side::Rust(rust) => rust.take(step, &State::default()),
        }
    }

    fn effects(&self) -> Vec<Listed> {
        match self {
            Side::Cpp(_, state) => state.effects.clone(),
            Side::Rust(rust) => rust.listing().2,
        }
    }

    fn numbers(&self) -> Numbers {
        match self {
            Side::Cpp(_, state) => state.as_numbers(),
            Side::Rust(rust) => rust.numbers().0,
        }
    }

    fn flags(&self) -> Flags {
        match self {
            Side::Cpp(_, state) => state.as_flags(),
            Side::Rust(rust) => rust.flags(),
        }
    }
}

fn cast(of: i16, left: i16, change: Change, costs: bool) -> Step {
    Step::Begin(Cast {
        of,
        left,
        change,
        mana: i32::from(costs),
        bonus: 0,
        by_the_other: true,
        form: false,
    })
}

// ---- spec/flags.spock ----

/// A flag, the race that has it, and what takes it away.
type Sample = (Flags, i16, Step);

fn samples() -> [Sample; 4] {
    let first = |flag| Flags::affected(flag);
    [
        (first(AffectFlags::FIRESHIELD), 55, Step::Dispel(50)),
        (
            Flags::more(MoreAffectFlags::COLDSHIELD),
            54,
            Step::Dispel(50),
        ),
        (
            first(AffectFlags::FLYING),
            10,
            Step::Off(AffectFlags::FLYING.0, 0),
        ),
        // No race has this one.
        (first(AffectFlags::INVISIBLE), 0, Step::Attack),
    ]
}

/// The items of the model `small`, with the places where they are worn.
const ITEMS: [(&str, usize); 2] = [("ring", 1), ("boots", 8)];
/// The effects, with spells that no dispel ends and nothing looks for.
const SPELLS: [(&str, i16); 2] = [("spell", 97), ("form", 140)];

struct Giving {
    sample: Sample,
    own: bool,
    worn: BTreeSet<&'static str>,
    /// Which of those that are worn give the flag.
    giving: BTreeSet<&'static str>,
    saves: u32,
}

impl Giving {
    fn new(side: &mut Side, seed: u64) -> Giving {
        let sample = samples()[(seed / 2 % 4) as usize].clone();
        let own = seed.is_multiple_of(2) && sample.1 != 0;
        side.take(&Step::Player(if own { sample.1 } else { 0 }));
        Giving {
            sample,
            own,
            worn: BTreeSet::new(),
            giving: BTreeSet::new(),
            saves: 0,
        }
    }

    /// As an item gives it, and as an effect does.
    fn change(&self) -> Change {
        let (affected, more) = (self.sample.0.affected.0, self.sample.0.more.0);
        let (on, by) = if more == 0 {
            (29, affected)
        } else {
            (48, more)
        };
        Change {
            on,
            by: by as i64,
            flags: 0,
        }
    }

    fn spells(&self, side: &Side, only_giving: bool) -> Vec<&'static str> {
        let effects = side.effects();
        let there = |of: i16| {
            let mut effects = effects.iter();
            effects.any(|e| e.of == of && (!only_giving || e.on == self.change().on))
        };
        let spells = SPELLS.into_iter().filter(|(_, of)| there(*of));
        spells.map(|(name, _)| name).collect()
    }

    fn step(&mut self, side: &mut Side, mistake: Mistake, action: &str, args: &[Value]) -> bool {
        let name = args.first().and_then(Value::as_str).unwrap_or_default();
        let item = ITEMS.into_iter().find(|(item, _)| *item == name);
        let there = self.worn.contains(name) || self.spells(side, false).contains(&name);
        match action {
            "come" if there => return false,
            "come" => {
                let gives = args[1].as_bool().unwrap();
                let change = if gives {
                    self.change()
                } else {
                    Change::default()
                };
                match item {
                    Some((item, place)) => {
                        let changes = vec![(change.on, change.by)];
                        side.take(&Step::Wear(
                            place,
                            Worn {
                                kind: 11,
                                value: 0,
                                changes,
                            },
                        ));
                        self.worn.insert(item);
                        if gives {
                            self.giving.insert(item);
                        }
                    }
                    None => {
                        let (_, of) = SPELLS.into_iter().find(|(n, _)| *n == name).unwrap();
                        side.take(&cast(of, 100, change, name == "form"));
                    }
                }
            }
            "go" if !there => return false,
            "go" => {
                let gave = self.giving.contains(name) || self.spells(side, true).contains(&name);
                match item {
                    Some((item, place)) => {
                        side.take(&Step::Take(place));
                        self.worn.remove(item);
                        self.giving.remove(item);
                    }
                    None => {
                        let (_, of) = SPELLS.into_iter().find(|(n, _)| *n == name).unwrap();
                        let place = side.effects().iter().position(|e| e.of == of).unwrap();
                        side.take(&Step::End(place));
                    }
                }
                if let Side::Rust(rust) = side {
                    let flag = self.sample.0;
                    match mistake {
                        Mistake::TakesItAlong if gave => rust.effects_mut().clear(flag),
                        Mistake::BringsItBack => rust.take(&Step::Save, &State::default()),
                        _ => {}
                    }
                }
            }
            "set_by_hand" => {
                let flag = self.sample.0;
                side.take(&Step::On(flag.affected.0, flag.more.0));
            }
            "take_away" => {
                side.take(&self.sample.2);
                side.take(&Step::Peace);
            }
            "save" => {
                self.saves += 1;
                side.take(if self.saves.is_multiple_of(2) {
                    &Step::Save
                } else {
                    &Step::Shape
                });
            }
            "login" => side.take(&Step::Login),
            "late_login" => match side {
                // What interpreter.c does after the login.
                Side::Cpp(..) => {
                    side.take(&Step::Login);
                    side.take(&Step::EndAll);
                }
                Side::Rust(rust) => {
                    let left = rust.leave();
                    rust.enter(left, 24 * 60 * 60);
                }
            },
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&self, side: &Side) -> Value {
        let flag = self.sample.0;
        let has = |flags: Flags| flags.without(flag) != flags;
        let mut there = self.spells(side, false);
        there.extend(&self.worn);
        let mut giving = self.spells(side, true);
        giving.extend(&self.giving);
        let seen = has(side.flags());
        let by_hand = match side {
            // Nobody sets it in the model of the C++ server.
            Side::Cpp(..) => false,
            // What is left without any giver.
            Side::Rust(rust) => {
                let mut effects: Effects = rust.effects().clone();
                effects.end_all();
                has(effects.flags(game::effects::Besides {
                    own: Flags::default(),
                    worn: &[],
                }))
            }
        };
        json!({
            "own": self.own,
            "there": there,
            "held": !seen && (self.own || !giving.is_empty()),
            "giving": giving,
            "by_hand": by_hand,
            "seen": seen,
        })
    }
}

// ---- spec/effects.spock ----

/// `APPLY_CHAR_WEIGHT`: each effect adds a hexadecimal digit of its own.
const WEIGHT: i8 = 10;
/// The number of the spell of `e0`.
const FIRST: i16 = 97;

#[derive(Default)]
struct Lives {
    /// What somebody weighs without any effect.
    weight: i32,
    outside: Option<Left>,
    used: BTreeSet<i16>,
    gone: BTreeSet<i16>,
    gone_before: BTreeSet<i16>,
    /// Every id that an effect of this name ever had, of whom, and whether before the last login.
    ids: BTreeMap<i16, Vec<(CharacterId, EffectId)>>,
    /// What went on counting, by mistake.
    twice: BTreeSet<i16>,
}

fn names<'a>(effects: impl IntoIterator<Item = &'a i16>) -> Vec<String> {
    effects
        .into_iter()
        .map(|which| format!("e{which}"))
        .collect()
}

impl Lives {
    fn new(side: &mut Side) -> Lives {
        side.take(&Step::Player(0));
        Lives {
            weight: side.numbers().weight,
            ..Lives::default()
        }
    }

    fn effects(&self, side: &Side, which: impl Fn(&Listed) -> bool) -> BTreeSet<i16> {
        let effects = side.effects();
        effects
            .iter()
            .filter(|effect| which(effect))
            .map(|effect| effect.of - FIRST)
            .collect()
    }

    fn all(&self, side: &Side) -> BTreeSet<i16> {
        match &self.outside {
            Some(left) => left.effects.iter().map(|e| e.spell - FIRST).collect(),
            None => self.effects(side, |_| true),
        }
    }

    fn learn_ids(&mut self, side: &Side) {
        if let (Side::Rust(rust), None) = (side, &self.outside) {
            for &(id, effect) in rust.effects().list() {
                let ids = self.ids.entry(effect.of - FIRST).or_default();
                if !ids.contains(&(rust.who(), id)) {
                    ids.push((rust.who(), id));
                }
            }
        }
    }

    fn step(&mut self, side: &mut Side, mistake: Mistake, action: &str, args: &[Value]) -> bool {
        let inside = self.outside.is_none();
        if (action == "enter") == inside && action != "late" {
            return false;
        }
        let which = args.first().and_then(Value::as_str);
        let which = which.map(|name| name[1..].parse::<i16>().unwrap());
        let flag = |place: usize| args[place].as_bool().unwrap();
        let before = self.all(side);
        match action {
            "begin" => {
                let which = which.unwrap();
                let (costs, is_short) = (flag(1), flag(2));
                if costs && is_short || !self.used.insert(which) {
                    return false;
                }
                let change = Change {
                    on: WEIGHT,
                    by: 1 << (4 * which),
                    flags: 0,
                };
                let left = if is_short { 0 } else { 1 };
                side.take(&cast(FIRST + which, left, change, costs));
                self.twice.remove(&which);
            }
            "end" => {
                let of = FIRST + which.unwrap();
                let Some(place) = side.effects().iter().position(|e| e.of == of) else {
                    return false;
                };
                side.take(&Step::End(place));
                let now = self.all(side);
                self.gone.extend(before.difference(&now));
            }
            "hour" => {
                side.take(&Step::Mana(if flag(0) { 100 } else { 0 }));
                side.take(&Step::Pulses(300));
                let now = self.all(side);
                self.gone.extend(before.difference(&now));
            }
            "late" => {
                let which = which.unwrap();
                let of_before = flag(1);
                let gone = if of_before {
                    &self.gone_before
                } else {
                    &self.gone
                };
                let Side::Rust(rust) = side else {
                    panic!("the C++ server takes back its timers")
                };
                if !gone.contains(&which) {
                    return false;
                }
                let now: Vec<_> = match inside {
                    true => rust
                        .effects()
                        .list()
                        .iter()
                        .map(|(id, _)| (rust.who(), *id))
                        .collect(),
                    false => Vec::new(),
                };
                for (who, id) in self.ids.get(&which).into_iter().flatten() {
                    if !now.contains(&(*who, *id)) {
                        let asked = match mistake {
                            Mistake::AsksWhoeverIsThere => rust.who(),
                            _ => *who,
                        };
                        rust.late(asked, *id);
                    }
                }
            }
            "quit" | "die" => {
                let Side::Rust(rust) = side else {
                    panic!("not in the model of the C++ server")
                };
                if action == "die" {
                    rust.take(&Step::EndAll, &State::default());
                }
                self.outside = Some(rust.leave());
                self.gone.extend(before);
            }
            "enter" => {
                let Side::Rust(rust) = side else {
                    panic!("not in the model of the C++ server")
                };
                let left = self.outside.take().unwrap();
                rust.enter(
                    left,
                    if flag(0) {
                        24 * 60 * 60
                    } else {
                        24 * 60 * 60 - 1
                    },
                );
                self.logged_in(side, mistake);
            }
            "login" => {
                self.gone.extend(before);
                side.take(&Step::Login);
                self.logged_in(side, mistake);
            }
            _ => panic!("no such step: {action}"),
        }
        self.learn_ids(side);
        true
    }

    fn logged_in(&mut self, side: &Side, mistake: Mistake) {
        self.gone_before.append(&mut self.gone);
        self.used = self.all(side);
        if mistake == Mistake::CountsTwice {
            self.twice = self.used.clone();
        }
    }

    fn state(&self, side: &Side) -> Value {
        // Each effect in spec/effects.spock has its own spell number. While
        // in the game the public cursor must account for each exactly once,
        // in body order, also after login, expiration or a late timer.
        if let (Side::Rust(rust), None) = (side, &self.outside) {
            let effects = rust.effects();
            let mut shown = effects.listing();
            for (_, effect) in effects.list() {
                assert_eq!(shown.take(), Some(effect.of));
            }
            assert_eq!(shown.take(), None);
        }
        let (costly, ending, weight) = match &self.outside {
            Some(left) => {
                let ending = left.effects.iter().filter(|e| e.duration == 0);
                let ending = ending.map(|e| e.spell - FIRST).collect();
                (BTreeSet::new(), ending, 0)
            }
            None => (
                self.effects(side, |e| e.mana > 0),
                self.effects(side, |e| e.hours == 0),
                side.numbers().weight - self.weight,
            ),
        };
        let counts = |which: i16| weight >> (4 * which) & 15;
        let mistake = |which: &i16| i32::from(self.twice.contains(which));
        let added = (0..3)
            .filter(|which| counts(*which) > 0)
            .collect::<Vec<_>>();
        let twice = (0..3).filter(|which| counts(*which) + mistake(which) > 1);
        json!({
            "in_game": self.outside.is_none(),
            "used": names(&self.used),
            "effects": names(&self.all(side)),
            "costly": names(&costly),
            "ending": names(&ending),
            "added": names(&added),
            "twice": names(&twice.collect::<Vec<_>>()),
            "gone": names(&self.gone),
            "gone_before": names(&self.gone_before),
        })
    }
}

enum About {
    Flags(Giving),
    Lives(Box<Lives>),
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [about, mode] = arguments.as_slice() else {
        panic!("about what, and which server?")
    };
    let mistake = match mode.as_str() {
        "--cpp" | "--rust" => Mistake::None,
        "--takes-it-along" => Mistake::TakesItAlong,
        "--brings-it-back" => Mistake::BringsItBack,
        "--counts-twice" => Mistake::CountsTwice,
        "--asks-whoever-is-there" => Mistake::AsksWhoeverIsThere,
        _ => panic!("no such server: {mode}"),
    };
    let mut side = Side::new(mode);
    let begin = |side: &mut Side, seed: u64| {
        if let Side::Rust(_) = side {
            *side = Side::new(mode);
        }
        match about.as_str() {
            "--flags" => About::Flags(Giving::new(side, seed)),
            "--lives" => About::Lives(Box::new(Lives::new(side))),
            _ => panic!("nothing is about {about}"),
        }
    };
    let mut now = begin(&mut side, 0);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => {
                // The run, as the seeds that spock gives are far apart.
                now = begin(&mut side, request["run"].as_u64().unwrap_or_default());
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                let args = request["args"].as_array().unwrap();
                let took = match &mut now {
                    About::Flags(giving) => giving.step(&mut side, mistake, action, args),
                    About::Lives(lives) => lives.step(&mut side, mistake, action, args),
                };
                if !took {
                    outcome = "refused";
                }
            }
            _ => break,
        }
        let state = match &now {
            About::Flags(giving) => giving.state(&side),
            About::Lives(lives) => lives.state(&side),
        };
        println!("{}", json!({"outcome": outcome, "state": state}));
        std::io::stdout().flush().unwrap();
    }
}
