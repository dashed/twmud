//! What a character, an item or a room is like, as `drive/programs.c` describes it.

use std::collections::BTreeMap;

use game::program::{Value, Variables};

use super::play::from_hex;

/// Characters and items have the numbers that the driver gave them when they were made, so none
/// of them ever means another one. A room has its number in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Who(pub i64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct What(pub i64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Where(pub i64);

pub type Held = Value<Who, What, Where>;
pub type Memory = Variables<Who, What, Where>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    Character(i64),
    Item(i64),
    Room(i64),
    World,
}

impl Id {
    pub fn read(kind: &str, number: &str) -> Id {
        let number = number.parse().unwrap();
        match kind {
            "c" => Id::Character(number),
            "i" => Id::Item(number),
            "r" => Id::Room(number),
            "w" => Id::World,
            _ => panic!("{kind} {number}?"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    numbers: BTreeMap<String, i64>,
    texts: BTreeMap<String, Vec<u8>>,
    lists: BTreeMap<String, Vec<i64>>,
    /// What is worn at a place, and where an exit leads.
    pairs: BTreeMap<String, BTreeMap<i64, i64>>,
    pub memory: Memory,
}

const TEXTS: [&str; 9] = [
    "name", "inshape", "short", "title", "desc", "long", "he", "him", "his",
];
const LISTS: [&str; 7] = [
    "carrying",
    "followers",
    "contains",
    "people",
    "contents",
    "characters",
    "items",
];

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator(',')
}

fn value(text: &str) -> Held {
    let (kind, value) = text.split_once(':').unwrap();
    let number = || value.parse::<i64>().unwrap();
    let known = || Some(number()).filter(|number| *number > 0);
    match kind {
        "-1" => Value::None,
        "0" => Value::Number(number()),
        "1" => Value::text(from_hex(value)),
        "2" => Value::Character(known().map(Who)),
        "3" => Value::Item(known().map(What)),
        "4" => Value::Room(Some(number()).filter(|room| *room >= 0).map(Where)),
        _ => panic!("{text}?"),
    }
}

impl Thing {
    /// The fields, and those that follow from them.
    pub fn read(words: &[&str]) -> (Thing, Thing) {
        let mut parts = words.split(|word| *word == "~");
        let mut next = || parts.next().map(Thing::fields).unwrap_or_default();
        (next(), next())
    }

    fn fields(words: &[&str]) -> Thing {
        let mut thing = Thing::default();
        for word in words {
            let (name, value_) = word.split_once('=').unwrap_or_else(|| panic!("{word}?"));
            let key = name.to_owned();
            if TEXTS.contains(&name) {
                let text = if value_ == "none" {
                    Vec::new()
                } else {
                    from_hex(value_)
                };
                thing.texts.insert(key, text);
            } else if LISTS.contains(&name) {
                let numbers = list(value_).map(|number| number.parse().unwrap());
                thing.lists.insert(key, numbers.collect());
            } else if name == "values" {
                for (place, number) in list(value_).enumerate() {
                    let number = number.parse().unwrap();
                    thing.numbers.insert(format!("value{place}"), number);
                }
            } else if name == "worn" || name == "exits" {
                let pairs = list(value_).map(|pair| pair.split_once(':').unwrap());
                let pairs = pairs.map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()));
                thing.pairs.insert(key, pairs.collect());
            } else if name == "vars" {
                let variables: Vec<&str> = list(value_).collect();
                for variable in variables.iter().rev() {
                    let (name, held) = variable.split_once(':').unwrap();
                    thing.memory.set(&from_hex(name), value(held));
                }
            } else {
                let number = value_.parse().unwrap_or_else(|_| panic!("{word}?"));
                thing.numbers.insert(key, number);
            }
        }
        thing
    }

    pub fn number(&self, name: &str) -> i64 {
        *self
            .numbers
            .get(name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn set_number(&mut self, name: &str, value: i64) {
        *self
            .numbers
            .get_mut(name)
            .unwrap_or_else(|| panic!("no {name}")) = value;
    }

    /// Somebody or something else, by its number, or 0 for nobody.
    pub fn other(&self, name: &str) -> Option<i64> {
        Some(self.number(name)).filter(|number| *number > 0)
    }

    pub fn text(&self, name: &str) -> &[u8] {
        self.texts.get(name).unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn set_text(&mut self, name: &str, text: &[u8]) {
        *self
            .texts
            .get_mut(name)
            .unwrap_or_else(|| panic!("no {name}")) = text.to_vec();
    }

    pub fn list(&self, name: &str) -> &[i64] {
        self.lists.get(name).unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn pair(&self, name: &str, place: usize) -> Option<i64> {
        let pairs = self.pairs.get(name).unwrap_or_else(|| panic!("no {name}"));
        pairs.get(&(place as i64)).copied()
    }

    pub fn set_pair(&mut self, name: &str, place: usize, value: i64) {
        self.pairs
            .get_mut(name)
            .unwrap()
            .insert(place as i64, value);
    }

    /// Takes over what is new since `before`, and leaves the rest as it is here.
    pub fn follow(&mut self, before: &Thing, new: &Thing) {
        fn changed<T: Clone + PartialEq>(
            mine: &mut BTreeMap<String, T>,
            before: &BTreeMap<String, T>,
            new: &BTreeMap<String, T>,
        ) {
            for (name, value) in new {
                if before.get(name) != Some(value) {
                    mine.insert(name.clone(), value.clone());
                }
            }
        }
        changed(&mut self.numbers, &before.numbers, &new.numbers);
        changed(&mut self.texts, &before.texts, &new.texts);
        changed(&mut self.lists, &before.lists, &new.lists);
        changed(&mut self.pairs, &before.pairs, &new.pairs);
    }

    /// What is not the same here and there, for a message.
    pub fn differences(&self, other: &Thing) -> Vec<String> {
        fn different<T: std::fmt::Debug + PartialEq>(
            mine: &BTreeMap<String, T>,
            other: &BTreeMap<String, T>,
        ) -> Vec<String> {
            let differ = mine
                .iter()
                .filter(|(name, value)| other.get(*name) != Some(value));
            let say = |(name, value)| format!("{name}: {value:?} and not {:?}", other.get(name));
            differ.map(say).collect()
        }
        let mut all = different(&self.numbers, &other.numbers);
        all.extend(different(&self.texts, &other.texts));
        all.extend(different(&self.lists, &other.lists));
        all.extend(different(&self.pairs, &other.pairs));
        if self.memory != other.memory {
            all.push(format!(
                "variables: {:?} and not {:?}",
                self.memory, other.memory
            ));
        }
        all
    }
}
