//! All bodies that can be played. A disconnected body keeps its place in
//! the world but cannot receive commands. Moving between the two states
//! requires no new arrival. Only loading a new body can return one.

use alloc::vec::Vec;

use super::{Links, Permit, admission::Grant};
use crate::session::{LoadRefusal, may_load, may_rename};

#[derive(Debug)]
pub struct Seats<N> {
    playing: Links<N>,
    adrift: Vec<N>,
}

/// Only a missing body leaves the grant with the same player at the menu.
#[derive(Debug)]
pub enum Return<N> {
    Back(N),
    Absent(Grant<N>),
    Refused,
}

impl<N: Eq + Clone> Seats<N> {
    pub const fn new() -> Self {
        Self {
            playing: Links::new(),
            adrift: Vec::new(),
        }
    }

    pub fn body(&self, id: u64) -> Option<&N> {
        self.playing.body(id)
    }

    pub fn controller(&self, body: &N) -> Option<u64> {
        self.playing.controller(body)
    }

    pub fn adrift(&self) -> &[N] {
        &self.adrift
    }

    fn place(&self, body: &N) -> Option<usize> {
        let mut i = 0;
        while i < self.adrift.len() {
            if self.adrift[i] == *body {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    pub fn has_adrift(&self, body: &N) -> bool {
        self.place(body).is_some()
    }

    pub fn may_load(&self, body: &N, at_menu: bool) -> Result<(), LoadRefusal> {
        may_load(
            self.has_adrift(body) || self.controller(body).is_some(),
            at_menu,
        )
    }

    /// A god loads a body without a player. Mark it present before returning the permit.
    pub fn load(&mut self, body: N, at_menu: bool) -> Result<Permit<N>, LoadRefusal> {
        match self.may_load(&body, at_menu) {
            Err(why) => Err(why),
            Ok(()) => {
                let (body, permit) = Permit::issue(body);
                self.adrift.push(body);
                Ok(permit)
            }
        }
    }

    /// A player arriving from the menu cannot create a body that is still here.
    pub fn enter(
        &mut self,
        id: u64,
        grant: Grant<N>,
        current: N,
        at_menu: bool,
    ) -> Option<Permit<N>> {
        let adrift = self.has_adrift(&current);
        self.playing.enter(id, grant, current, adrift, at_menu)
    }

    /// A failed reservation leaves the seat adrift. Only success moves it.
    pub fn back(&mut self, id: u64, grant: Grant<N>) -> Return<N> {
        match self.place(grant.confirmed()) {
            None => Return::Absent(grant),
            Some(i) => {
                let body = self.adrift[i].clone();
                match self.playing.reserve(id, grant, body) {
                    Err(_) => Return::Refused,
                    Ok(()) => Return::Back(self.adrift.remove(i)),
                }
            }
        }
    }

    /// Keep a body in the world when its current link ends. A late end is a no-op.
    pub fn disconnect(&mut self, id: u64) -> Option<N> {
        match self.playing.release(id) {
            None => None,
            Some(body) => {
                self.adrift.push(body.clone());
                Some(body)
            }
        }
    }

    pub fn to_menu(&mut self, id: u64) -> Option<Grant<N>> {
        self.playing.to_menu(id)
    }

    /// The player is purged or entry failed. There is no body to leave adrift.
    pub fn discard(&mut self, id: u64) -> Option<N> {
        self.playing.release(id)
    }

    pub fn gone(&mut self, body: &N) -> bool {
        match self.place(body) {
            None => false,
            Some(i) => {
                self.adrift.remove(i);
                true
            }
        }
    }

    /// Other connections may be waiting at a login prompt or at the menu.
    pub fn may_rename(&self, old: &N, new: &N, in_use: bool) -> bool {
        may_rename(
            *old == *new,
            in_use || self.controller(new).is_some(),
            self.has_adrift(new),
        )
    }

    /// Called once the files have moved. Replace the name of the existing
    /// seat and retain its controller, if any. Return precisely the former spelling.
    pub fn rename(&mut self, old: &N, new: N, in_use: bool) -> Option<N> {
        if !self.may_rename(old, &new, in_use) {
            return None;
        }
        if let Some(id) = self.controller(old) {
            return self.playing.connected.insert(id as u128, new);
        }
        match self.place(old) {
            None => None,
            Some(i) => Some(core::mem::replace(&mut self.adrift[i], new)),
        }
    }
}

impl<N: Eq + Clone> Default for Seats<N> {
    fn default() -> Self {
        Self::new()
    }
}
