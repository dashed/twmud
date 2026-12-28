//! What the save of each player says of them, for whoever asks who is known: [`fame`](crate::fame).
//!
//! It is what the file has, whatever its player gained since, and only [`crate::player::away`] says it.

use std::collections::BTreeMap;

use super::World;
use crate::class::Levels;
use crate::save::{Character, Save};

/// What a save says of its player.
#[derive(Clone, Debug)]
pub struct Renown {
    pub name: Vec<u8>,
    pub race: i16,
    pub levels: Levels,
    /// 0 for a mortal.
    pub trust: i32,
    /// See [`God::position`](savefile::record::God).
    pub position: i32,
    pub alignment: i32,
    pub charisma: i32,
    /// In the hand and in the bank.
    pub gold: i64,
    /// The points of a hero that a vote has given them.
    pub given: i32,
    /// When they were saved the last time.
    pub logon: i64,
}

impl Renown {
    fn of(is: &Character) -> Renown {
        Renown {
            name: is.names.name.as_bytes().to_vec(),
            race: is.race,
            levels: Levels(std::array::from_fn(|class| is.levels.now[class])),
            trust: is.trust.into(),
            position: is.god.position,
            alignment: is.alignment,
            charisma: is.abilities.charisma.into(),
            gold: i64::from(is.points.gold) + i64::from(is.points.bank),
            given: is.points.hero,
            logon: is.times.logon.into(),
        }
    }
}

/// Everybody who has a save, by the name in small letters.
#[derive(Clone, Debug, Default)]
pub struct Known(BTreeMap<Vec<u8>, Renown>);

impl Known {
    /// This is in the save of its player now.
    pub fn add(&mut self, save: &Save) {
        self.add_character(&save.character);
    }

    /// The lists need only a complete character, never equipment or aliases.
    pub(crate) fn add_character(&mut self, who: &Character) {
        let is = Renown::of(who);
        self.0.insert(is.name.to_ascii_lowercase(), is);
    }

    /// Whether there is a save of this name.
    pub fn has(&self, name: &[u8]) -> bool {
        self.0.contains_key(&name.to_ascii_lowercase())
    }

    /// By name.
    pub fn all(&self) -> impl Iterator<Item = &Renown> {
        self.0.values()
    }

    pub(super) fn forget(&mut self, name: &[u8]) {
        self.0.remove(&name.to_ascii_lowercase());
    }
}

impl World {
    pub fn known(&self) -> &Known {
        &self.known
    }

    /// A save says this from now on.
    pub(crate) fn save_says(&mut self, save: &Save) {
        self.known.add(save);
    }

    /// All saves have been read again, and they say this.
    pub(crate) fn saves_say(&mut self, known: Known) {
        self.known = known;
    }
}
