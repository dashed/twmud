//! What is left of programs between one and the next.

use std::collections::BTreeMap;

use crate::commands::LONGEST_LINE;
use crate::world::live::{CharacterId, ItemId, RoomId, World};

use super::old::Act;
use super::text::is_word;
use super::value::Value;
use super::world::{Owner, Variables};

/// With whom or what something is.
type With = Owner<CharacterId, ItemId, RoomId>;
type Left = Variables<CharacterId, ItemId, RoomId>;

/// The variables that programs have left with somebody or something, and what monsters have seen and
/// not acted on yet. Neither is ever saved.
#[derive(Debug, Default)]
pub struct Memory {
    variables: BTreeMap<With, Left>,
    seen: BTreeMap<CharacterId, Act<CharacterId, ItemId>>,
    /// What everybody else has.
    nothing: Left,
}

impl Memory {
    pub fn of(&self, with: With) -> &Left {
        self.variables.get(&with).unwrap_or(&self.nothing)
    }

    pub fn leave(&mut self, with: With, name: &[u8], value: Value<CharacterId, ItemId, RoomId>) {
        self.variables.entry(with).or_default().set(name, value);
    }

    /// In the place of what they saw before.
    pub fn saw(&mut self, who: CharacterId, act: Act<CharacterId, ItemId>) {
        self.seen.insert(who, act);
    }

    pub fn forgets_what_they_saw(&mut self, who: CharacterId) -> Option<Act<CharacterId, ItemId>> {
        self.seen.remove(&who)
    }

    /// Nobody can ask any more for what was with whoever is gone. This only makes room.
    pub fn forgets_the_gone(&mut self, world: &World) {
        self.seen.retain(|who, _| world.character(*who).is_some());
        self.variables.retain(|with, _| match with {
            Owner::Character(who) => world.character(*who).is_some(),
            Owner::Item(item) => world.item(*item).is_some(),
            Owner::Room(room) => world.room(*room).is_some(),
        });
    }
}

/// A line ready to be interpreted. Substitution can supply new words even when no program
/// is running. An ordinary line, including an alias without substitutions, keeps its own limit.
pub enum CommandLine<'a> {
    Plain(&'a [u8]),
    Expanded(Vec<u8>),
}

impl CommandLine<'_> {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Plain(line) => line,
            Self::Expanded(line) => line,
        }
    }
}

impl Memory {
    /// `do_vprint` in act.other.c. Substitute once. The result is a new command, so the caller
    /// hands it back to the interpreter with the rights of the original line.
    pub fn vprint<'a>(
        &self,
        world: &World,
        who: CharacterId,
        mut line: &'a [u8],
    ) -> CommandLine<'a> {
        while let Some(rest) = line.strip_prefix(b" ") {
            line = rest;
        }
        if !line.contains(&b'~') {
            return CommandLine::Plain(line);
        }
        let variables = self.of(Owner::Character(who));
        let mut out = Vec::new();
        while !line.is_empty() && out.len() < LONGEST_LINE {
            let Some(rest) = line.strip_prefix(b"~") else {
                out.push(line[0]);
                line = &line[1..];
                continue;
            };
            if let Some(rest) = rest.strip_prefix(b"~") {
                out.push(b'~');
                line = rest;
                continue;
            }
            let end = rest
                .iter()
                .position(|byte| !is_word(*byte))
                .unwrap_or(rest.len());
            let (name, rest) = rest.split_at(end);
            line = rest;
            let Some(value) = variables.get(name) else {
                continue;
            };
            let mut add = |bytes: &[u8]| {
                let take = bytes.len().min(LONGEST_LINE - out.len());
                out.extend_from_slice(&bytes[..take]);
            };
            match value {
                Value::Number(number) => add(number.to_string().as_bytes()),
                Value::Text(text) => add(text.bytes()),
                Value::Character(Some(id)) => {
                    let is = world.character(*id);
                    add(is.map_or(&b"---"[..], |is| is.about().short_description.as_bytes()));
                }
                Value::Character(None) | Value::Item(_) | Value::Room(_) | Value::None => {
                    add(b"---")
                }
            }
        }
        CommandLine::Expanded(out)
    }
}
