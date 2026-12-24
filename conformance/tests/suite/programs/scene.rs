//! Generated histories: who is there, what they are like, and what happens.

use std::collections::BTreeSet;

use ephyra::Source;
use game::world::template;

use super::{GUARD, OTHER_GUARD, ROOM};
use conformance::programs::play::{Event, Fire, Hex, Known, Owner, Place, Request};
use conformance::programs::tables::Tables;

const LOAF: i64 = 3010;

/// What the programs of somebody are about: the words and numbers in them.
#[derive(Clone, Debug, Default)]
pub struct Hints {
    pub words: Vec<String>,
    /// What the triggers wait for: the command that somebody has to type, or what they have to say.
    pub heads: Vec<String>,
    /// The names of the variables that the programs leave with somebody.
    pub variables: BTreeSet<String>,
    pub monsters: Vec<i64>,
    pub items: Vec<i64>,
    pub rooms: Vec<i64>,
    /// The names of the triggers that have a program.
    pub triggers: BTreeSet<String>,
    pub old_triggers: BTreeSet<&'static str>,
}

impl Hints {
    fn numbers(&mut self, tables: &Tables, text: &str) {
        for word in text.split(|c: char| !c.is_ascii_digit()) {
            let Ok(number) = word.parse::<i64>() else {
                continue;
            };
            // Small ones are seldom about a room or a monster.
            if number < 100 {
                continue;
            }
            if tables.monsters.contains(&number) {
                self.monsters.push(number);
            }
            if tables.items.iter().any(|(other, _)| *other == number) {
                self.items.push(number);
            }
            if tables.rooms.contains_key(&number) {
                self.rooms.push(number);
            }
        }
    }

    /// An item that has all these names, as `letter-mr-i-dury`, if there is one.
    fn called(&mut self, tables: &Tables, names: &str) {
        let has_all = |item: &str| {
            let has: BTreeSet<&str> = item.split(' ').collect();
            names.split('-').all(|name| has.contains(name))
        };
        let found = tables
            .items
            .iter()
            .find(|(_, item)| has_all(&String::from_utf8_lossy(item)));
        self.items.extend(found.map(|(number, _)| *number));
    }

    pub fn script(&mut self, tables: &Tables, script: &template::Script) {
        for function in &script.functions {
            let head = function.parameters.to_string();
            if function.is_trigger() || function.name.to_string() == "track_prog" {
                self.triggers
                    .insert(function.name.to_string().to_lowercase());
            }
            let words = head
                .split(',')
                .map(|word| word.trim().trim_matches('"').to_owned());
            let words = words.filter(|word| !word.contains('=') && !word.is_empty());
            let words: Vec<String> = words.collect();
            match &*function.name.to_string().to_lowercase() {
                "give_prog" => words.iter().for_each(|names| self.called(tables, names)),
                "command_prog" | "speech_prog" => self.heads.extend(words.first().cloned()),
                _ => {}
            }
            self.words.extend(words);
            let code = function.code.to_string();
            for call in code.split("Var(").skip(1) {
                let name = call.split('"').nth(1).unwrap_or_default();
                self.variables.insert(name.to_owned());
            }
            let texts = code.split('"').skip(1).step_by(2);
            self.words
                .extend(texts.filter(|text| text.len() < 30).map(String::from));
            self.numbers(tables, &code);
        }
        for constant in &script.constants {
            self.numbers(tables, &constant.expression.to_string());
        }
    }

    pub fn old(&mut self, tables: &Tables, program: &template::OldProgram) {
        self.old_triggers.insert(program.trigger.name());
        let argument = program.argument.to_string();
        let argument = argument.trim();
        self.words
            .push(argument.strip_prefix("p ").unwrap_or(argument).to_owned());
        self.words.extend(argument.split(' ').map(String::from));
        self.numbers(tables, &program.commands.to_string());
    }
}

fn some<T: Clone>(g: &mut Source, all: &[T], otherwise: T) -> T {
    if all.is_empty() || g.bool_with(0.2) {
        otherwise
    } else {
        g.pick(all).clone()
    }
}

/// Somebody or something that has got a number in the history.
#[derive(Default)]
struct There {
    characters: Vec<Known>,
    items: Vec<Known>,
}

/// A history about one owner of programs, who is the first character or item in it.
pub fn scene(
    g: &mut Source,
    owner: Owner,
    number: i64,
    hints: &Hints,
    more: &Tables,
) -> Vec<Request> {
    let mut history = Vec::new();
    let room = match owner {
        Owner::Room => number,
        Owner::Zone => {
            let from = if number == 0 {
                0
            } else {
                more.zones[number as usize - 1].0
            };
            let mut rooms = more.rooms.range(from..more.zones[number as usize].0);
            rooms.next().map_or(ROOM, |(room, _)| *room)
        }
        _ => some(g, &hints.rooms, ROOM),
    };
    let (mut characters, mut items) = (0, 0);
    let mut person = |g: &mut Source, history: &mut Vec<Request>, monster: Option<i64>| {
        let at = if g.bool_with(0.85) {
            room
        } else {
            some(g, &hints.rooms, ROOM)
        };
        history.push(match monster {
            Some(number) => Request::Mob(number, at),
            None => Request::Player {
                name: g.pick(&["anna", "bert", "Zoe", "guard"]),
                room: at,
                sex: g.int(0..3),
                level: *g.pick(&[1, 5, 10, 20, 35, 50, 51, 58]),
            },
        });
        characters += 1;
        characters
    };
    let mut there = There::default();
    if owner == Owner::Mob {
        there.characters.push(person(g, &mut history, Some(number)));
    }
    let player = person(g, &mut history, None);
    there.characters.push(player);
    for _ in 0..g.int(0..4) {
        let kind = match g.int(0..5) {
            0 => None,
            1 if owner == Owner::Mob => Some(number),
            _ => {
                let other = *g.pick(&[GUARD, OTHER_GUARD]);
                Some(some(g, &hints.monsters, other))
            }
        };
        there.characters.push(person(g, &mut history, kind));
    }
    let mut kinds = Vec::new();
    if owner == Owner::Object {
        kinds.push(number);
    }
    for _ in 0..g.int(0..5) {
        kinds.push(some(g, &hints.items, LOAF));
    }
    for kind in kinds {
        let who = *g.pick(&there.characters);
        let place = match g.int(0..6) {
            0 | 1 => Place::Held(player),
            2 => Place::Held(who),
            3 => Place::Room(room),
            4 => Place::Worn(who, g.int(0..19)),
            _ if items > 0 => Place::Inside(g.int(1..=items)),
            _ => Place::Held(player),
        };
        // Two things cannot be worn at the same place.
        let taken = history.iter().any(|request| match (request, place) {
            (Request::Item(_, Place::Worn(a, b)), Place::Worn(who, at)) => (*a, *b) == (who, at),
            _ => false,
        });
        let place = if taken { Place::Held(player) } else { place };
        history.push(Request::Item(kind, place));
        items += 1;
        there.items.push(items);
    }
    for room in hints.rooms.iter().copied().chain([room, 3005]) {
        history.push(Request::Watch(room));
    }
    history.push(Request::Time(
        g.int(0..24),
        g.int(0..30),
        g.int(0..12),
        g.int(400..500),
    ));
    history.push(Request::Pulse(g.int(0..200)));
    for _ in 0..g.int(0..8) {
        history.push(field(g, &there.characters, hints));
    }
    for name in &hints.variables {
        if g.bool_with(0.6) {
            let who = *g.pick(&there.characters);
            let value = match g.int(0..4) {
                0 => format!("0:{}", g.int(0..5)),
                1 => format!("2:{}", g.pick(&there.characters)),
                _ => format!("1:{}", Hex(some(g, &hints.words, "red".into()).as_bytes())),
            };
            history.push(Request::Variable(format!("c{who}"), name.clone(), value));
        }
    }
    for _ in 0..g.int(1..5) {
        let at = *g.pick(&[1, 1, 1, 2, 2, 3, 4, 7]);
        let event = event(g, owner, &there, hints, room);
        history.push(Request::When(at, event));
    }
    for _ in 0..g.int(3..9) {
        history.push(Request::Fire(fire(g, owner, &there, hints)));
    }
    history
}

/// Something that somebody is like.
fn field(g: &mut Source, characters: &[Known], hints: &Hints) -> Request {
    let who = *g.pick(characters);
    let (what, value) = match g.int(0..15) {
        0 => ("aff", *g.pick(&[0, 2, 0x4000, 0x20000, 0x40_0000, 1 << 18])),
        1 => ("pos", g.int(0..10)),
        2 => ("hit", g.int(-10..100)),
        3 => ("mana", g.int(0..100)),
        4 => ("gold", *g.pick(&[0, 1, 99, 100, 5000, 1_000_000])),
        5 => ("align", *g.pick(&[-1000, -350, -349, 0, 349, 350, 1000])),
        6 => ("class", g.int(0..12)),
        7 => ("sex", g.int(0..3)),
        8 => ("trust", g.int(0..2)),
        9 => ("mpstate", g.int(0..5)),
        10 => ("qnum", g.int(0..5)),
        11 => ("fighting", *g.pick(characters)),
        12 => ("hunting", g.int(0..2)),
        13 => {
            let usual = *g.pick(&[3001, 0, 16100]);
            ("home", some(g, &hints.rooms, usual))
        }
        _ => {
            let leader = *g.pick(characters);
            if leader == who {
                return Request::Set(who, "sex", "2".into());
            }
            ("master", leader)
        }
    };
    Request::Set(who, what, value.to_string())
}

fn event(g: &mut Source, owner: Owner, there: &There, hints: &Hints, room: i64) -> Event {
    let who = *g.pick(&there.characters);
    match g.int(0..10) {
        0 | 1 => Event::Gone(who),
        2 if !there.items.is_empty() => Event::Lost(*g.pick(&there.items)),
        3 => Event::Move(who, some(g, &hints.rooms, 3005)),
        4 => Event::Move(who, room),
        5 => Event::Follow(who, *g.pick(&there.characters)),
        6 => Event::Again(there.characters[0]),
        _ => Event::Fire(fire(g, owner, there, hints)),
    }
}

/// What a player has to say or type for a program to begin, most often.
fn awaited(g: &mut Source, hints: &Hints) -> String {
    if hints.heads.is_empty() || g.bool_with(0.4) {
        words(g, hints)
    } else {
        g.pick(&hints.heads).clone()
    }
}

/// Something that a player could say or type.
fn words(g: &mut Source, hints: &Hints) -> String {
    let mut text = some(g, &hints.words, "hello".into());
    if g.bool_with(0.3) {
        text += " ";
        text += &some(g, &hints.words, "there".into());
    }
    if g.bool_with(0.2) {
        text.to_uppercase()
    } else {
        text
    }
}

/// Something that starts a program, most often one that the owner has.
fn fire(g: &mut Source, owner: Owner, there: &There, hints: &Hints) -> Fire {
    let who = *g.pick(&there.characters);
    let mob = there.characters[0];
    let item = there.items.first().copied().unwrap_or(1);
    let any_item = if there.items.is_empty() {
        1
    } else {
        *g.pick(&there.items)
    };
    let has_item = !there.items.is_empty();
    let old: Vec<&str> = hints.old_triggers.iter().copied().collect();
    let new: Vec<&str> = hints.triggers.iter().map(String::as_str).collect();
    let is_old = !old.is_empty() && (new.is_empty() || g.bool());
    if owner == Owner::Mob && is_old {
        return match *g.pick(&old) {
            "act_prog" => match g.bool() {
                true => Fire::Act {
                    mob,
                    actor: who,
                    item: if has_item { any_item } else { 0 },
                    target: format!("{}{}", g.pick(&["c", "i"]), g.int(1..4)),
                    text: words(g, hints),
                },
                false => Fire::Who("acts", mob),
            },
            "speech_prog" => Fire::Said("speech", who, words(g, hints)),
            "rand_prog" => Fire::Who("random", mob),
            "fight_prog" => Fire::Two("fight", mob, who),
            "death_prog" => Fire::Two("death", mob, who),
            "health_prog" => Fire::Two("health", mob, who),
            "entry_prog" => Fire::Who("entry", mob),
            "greet_prog" | "all_greet_prog" => Fire::Who("greet", who),
            "give_prog" if has_item => Fire::Three("give", mob, who, any_item),
            "bribe_prog" => Fire::Three("bribe", mob, who, *g.pick(&[1, 50, 100, 1000, 100_000])),
            "spell_prog" => Fire::Three("spell", mob, who, g.int(1..200)),
            _ => Fire::Two("weather", mob, *g.pick(&[1, 8, 12, 20, 24])),
        };
    }
    let trigger = if new.is_empty() {
        "speech_prog"
    } else {
        *g.pick(&new)
    };
    match (owner, trigger) {
        (Owner::Zone, "death_prog") => Fire::Who("zdeath", who),
        (Owner::Zone, "track_prog") => Fire::Who("ztrack", who),
        (Owner::Zone, _) => Fire::Who("zarena", who),
        (_, "speech_prog") => {
            let name = if owner == Owner::Room {
                "rspeech"
            } else {
                "speech2"
            };
            Fire::Said(name, who, awaited(g, hints))
        }
        (_, "command_prog") => {
            let name = match owner {
                Owner::Mob => "command",
                Owner::Object => "ocommand",
                _ => "rcommand",
            };
            Fire::Typed(name, who, awaited(g, hints), words(g, hints))
        }
        (Owner::Object, "rand_prog") => Fire::All("orandom"),
        (Owner::Room, _) => Fire::All("rrandom"),
        (Owner::Object, "wear_prog") => Fire::Two("wear", item, who),
        (Owner::Object, "remove_prog") => Fire::Two("remove", item, who),
        (Owner::Object, "get_prog") => Fire::Two("get", item, who),
        (Owner::Object, "drop_prog") => Fire::Two("drop", item, who),
        (Owner::Object, _) => Fire::Two("ofight", who, mob),
        (_, "greet_prog" | "all_greet_prog") => Fire::Who("greet2", who),
        (_, "rand_prog") => Fire::Who("random2", mob),
        (_, "give_prog") if has_item => Fire::Three("give2", mob, who, any_item),
        (_, "death_prog") => Fire::Two("death2", mob, who),
        (_, "fight_prog") => Fire::Two("fight2", mob, who),
        (_, "entry_prog") => Fire::Who("entry2", mob),
        (_, "kill_prog") => Fire::Two("kill2", mob, who),
        _ => Fire::Two("weather2", mob, *g.pick(&[1, 8, 12, 20, 24])),
    }
}
