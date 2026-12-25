//! By which texts others see a god come and go: `poofin` and `poofout`. And where a god is at home.

use super::super::{CharacterId, World};
use super::Who;
use crate::save::ShortText;
use crate::save::record::Poofs;
use crate::world::number::RoomNumber;
use crate::world::template::WithCodes;

/// One of the two texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poof {
    Arrival,
    Departure,
}

impl Poof {
    /// `BIT_POOF_IN` and `BIT_POOF_OUT`, in the save as well.
    const fn bit(self) -> i8 {
        match self {
            Poof::Arrival => 1,
            Poof::Departure => 2,
        }
    }
}

impl World {
    fn poofs(&self, body: CharacterId) -> Option<&Poofs> {
        Some(match &self.character(body)?.who {
            Who::Player(_, player) => &player.rank.poofs,
            Who::Monster(monster) | Who::Shape(monster) => &monster.chosen.poofs,
        })
    }

    fn poofs_mut(&mut self, body: CharacterId) -> Option<&mut Poofs> {
        Some(match &mut self.characters.get_mut(body)?.who {
            Who::Player(_, player) => &mut player.rank.poofs,
            Who::Monster(monster) | Who::Shape(monster) => &mut monster.chosen.poofs,
        })
    }

    /// What others read as this body comes or goes by the will of a god, if it has a text for that. The
    /// codes in it are read: the god may name themselves.
    pub fn poof(&self, body: CharacterId, which: Poof) -> Option<WithCodes> {
        let poofs = self.poofs(body)?;
        let text = match which {
            Poof::Arrival => &poofs.arrival,
            Poof::Departure => &poofs.departure,
        };
        let is_there = self.has_set(body, which) && !text.as_bytes().is_empty();
        is_there.then(|| WithCodes::of_a_god(text.as_bytes()))
    }

    /// Whether a text was given for it, also an empty one.
    pub fn has_set(&self, body: CharacterId, which: Poof) -> bool {
        self.poofs(body)
            .is_some_and(|poofs| poofs.set & which.bit() != 0)
    }

    /// This is what others read from now on, or what they read of everybody else.
    pub fn sets_poof(&mut self, body: CharacterId, which: Poof, text: Option<ShortText>) {
        let Some(poofs) = self.poofs_mut(body) else {
            return;
        };
        match text {
            Some(_) => poofs.set |= which.bit(),
            None => poofs.set &= !which.bit(),
        }
        let kept = match which {
            Poof::Arrival => &mut poofs.arrival,
            Poof::Departure => &mut poofs.departure,
        };
        *kept = text.unwrap_or_default();
    }

    /// They are at home here from now on: `GET_HOME`.
    pub fn is_at_home(&mut self, body: CharacterId, room: RoomNumber) {
        if let (Some(player), Ok(room)) = (self.player_mut(body), i32::try_from(room.0)) {
            player.home.town = room;
        }
    }
}
