//! What a player pays for a room in an inn. Their save has to have it before they leave, and they may still
//! have to stay: see [`Lodged`].

use super::character::player::HOUSED;
use super::money::{CannotPay, Outside, Purse};
use super::{CharacterId, World};

/// They have paid, and their save may be written: `player::saving::keep_lodged` does that, and gives all
/// back that is in here if there is no save. Nobody can keep a copy.
#[derive(Debug)]
#[must_use = "they have paid: they leave now, or have it back"]
pub struct Lodged {
    who: CharacterId,
    paid: u32,
    rent: i32,
    deletion: i16,
    dropped: i32,
}

impl Lodged {
    pub fn who(&self) -> CharacterId {
        self.who
    }
}

impl World {
    /// A player leaves by an inn, where each day costs what they were asked for.
    pub fn rents(&mut self, who: CharacterId) -> Lodged {
        self.lodges(who, 0)
    }

    /// They pay once, from what is in their hand, for as long as they stay away.
    pub fn checks_in(&mut self, who: CharacterId, price: u32) -> Result<Lodged, CannotPay> {
        self.pay(Purse::Hand(who), INN, price)?;
        let lodged = self.lodges(who, price);
        if let Some(player) = self.player_mut(who) {
            player.home.rent = 0;
            player.account.deletion |= HOUSED;
        }
        Ok(lodged)
    }

    fn lodges(&mut self, who: CharacterId, paid: u32) -> Lodged {
        let mut lodged = Lodged {
            who,
            paid,
            rent: 0,
            deletion: 0,
            dropped: 0,
        };
        if let Some(player) = self.player_mut(who) {
            (lodged.rent, lodged.deletion) = (player.home.rent, player.account.deletion);
            // Whoever takes a room has not just lost their link.
            lodged.dropped = std::mem::take(&mut player.account.dropped);
        }
        lodged
    }

    /// They stay in the game, with all as it was before they paid.
    pub(crate) fn has_no_room(&mut self, lodged: Lodged) {
        let Lodged {
            who,
            paid,
            rent,
            deletion,
            dropped,
        } = lodged;
        let back = self.pay(INN, Purse::Hand(who), paid);
        debug_assert!(back.is_ok(), "{who:?} had it a moment ago: {back:?}");
        if let Some(player) = self.player_mut(who) {
            player.home.rent = rent;
            (player.account.deletion, player.account.dropped) = (deletion, dropped);
        }
    }
}

const INN: Purse = Purse::Outside(Outside::Spent);
