//! Commands with no handler in the Rust server.

use std::collections::BTreeMap;
use std::fmt;

use game::commands::{Command, Handler};

use crate::handlers;

/// All commands that share this missing handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Missing(Handler);

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let served = Command::all().filter(|command| command.handler() == self.0);
        let names: Vec<&str> = served.map(Command::name).collect();
        write!(f, "command {}", names.join(", "))
    }
}

/// How often the game came to each since the server started.
#[derive(Clone, Debug, Default)]
pub struct Asked(BTreeMap<Missing, u64>);

impl Asked {
    pub fn asks(&mut self, handler: Handler) {
        *self.0.entry(Missing(handler)).or_default() += 1;
    }

    pub fn iter(&self) -> impl Iterator<Item = (Missing, u64)> {
        self.0.iter().map(|(what, count)| (*what, *count))
    }
}

/// All of them.
pub fn all() -> impl Iterator<Item = Missing> {
    let mut handlers: Vec<Handler> = Command::all().map(Command::handler).collect();
    handlers.sort();
    handlers.dedup();
    let handlers = handlers.into_iter();
    let commands = handlers.filter(|handler| {
        handlers::doing(*handler).is_none() && !handlers::LEFT_OUT.contains(handler)
    });
    commands.map(Missing)
}
