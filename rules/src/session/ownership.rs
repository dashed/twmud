//! The live right to control a body, and the one use of a new body's arrival.
//!
//! Seats holds the bodies in the world, including those whose links have gone.
//! While connected, the only copy of its name that confers control is in this table.
//! Names compare as the game compares them, including the spelling of old saves.

use crate::table::Table;

#[derive(Debug)]
pub struct Links<N> {
    connected: Table<N>,
}

impl<N: Eq> Links<N> {
    pub const fn new() -> Self {
        Self {
            connected: Table::new(),
        }
    }

    pub fn body(&self, id: u64) -> Option<&N> {
        self.connected.get(id as u128)
    }

    pub fn controller(&self, body: &N) -> Option<u64> {
        let mut i = 0;
        while i < self.connected.len() {
            if let Some(entry) = self.connected.at(i)
                && entry.value == *body
            {
                return Some(entry.key as u64);
            }
            i += 1;
        }
        None
    }

    /// Only a free link may accept an unclaimed body. A refusal returns the seat unchanged.
    pub fn attach(&mut self, id: u64, body: N) -> Result<(), N> {
        if self.body(id).is_some() || self.controller(&body).is_some() {
            return Err(body);
        }
        self.connected.insert(id as u128, body);
        Ok(())
    }

    /// A delayed disconnect of the former controller cannot unseat the new one.
    pub fn release(&mut self, id: u64) -> Option<N> {
        self.connected.remove(id as u128)
    }
}

impl<N: Eq> Default for Links<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// One new seat issues one right of entry. Moving an existing seat never issues another.
#[derive(Debug)]
pub struct Permit<N> {
    issued: Option<N>,
}

impl<N: Clone + Eq> Permit<N> {
    pub fn issue(body: N) -> (N, Self) {
        let issued = Some(body.clone());
        (body, Self { issued })
    }

    // Keep this projection in the translation. Aeneas treats Option::as_ref as external.
    pub fn body(&self) -> Option<&N> {
        match &self.issued {
            Some(name) => Some(name),
            None => None,
        }
    }

    /// Restore the spelling in a save only if it names the same character.
    pub fn spell(&mut self, spelling: N) {
        if let Some(name) = self.body()
            && *name == spelling
        {
            self.issued = Some(spelling);
        }
    }

    pub fn spend(&mut self) -> Option<N> {
        self.issued.take()
    }
}

pub mod admission;
pub mod seats;
