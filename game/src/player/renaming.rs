//! The order in RenameChar. The command has already checked the target and the god.

use crate::auction::{self, Auctioning};
use crate::save::FileName;
use crate::session::{Name, NotRenamed, Sessions};
use crate::world::live::{CharacterId, World};

pub struct Request {
    who: CharacterId,
    old: Name,
    new: Name,
}

pub struct AfterPayments(Request);

impl Request {
    /// Only a different, unoccupied name is a reason to try paying outstanding debts.
    pub fn check<E>(
        world: &World,
        sessions: &Sessions,
        who: CharacterId,
        name: &[u8],
        taken: impl FnOnce(&FileName) -> Result<bool, E>,
    ) -> Result<Self, NotRenamed<E>> {
        let Some(login) = world.character(who).and_then(|is| is.login()) else {
            return Err(NotRenamed::NotInTheWorld);
        };
        let old = login.name().clone();
        let new = sessions.proposed_name(&old, name)?;
        if old != new {
            let file = FileName::of(new.as_bytes()).ok_or(NotRenamed::NoFile)?;
            if taken(&file).map_err(NotRenamed::Files)? {
                return Err(NotRenamed::Taken);
            }
        }
        Ok(Self { who, old, new })
    }

    #[must_use]
    pub fn pay(self, game: &mut impl Auctioning) -> AfterPayments {
        if self.old != self.new {
            auction::pay_what_is_owed(game);
        }
        AfterPayments(self)
    }
}

impl AfterPayments {
    /// Move only after the sweep, even when the file action itself may fail.
    pub fn change<E>(
        self,
        world: &mut World,
        sessions: &mut Sessions,
        moves: impl FnOnce(&FileName, &FileName) -> Result<(), NotRenamed<E>>,
    ) -> Result<(), NotRenamed<E>> {
        let Request { who, old, new } = self.0;
        if world.find_player(&old) != Some(who) {
            return Err(NotRenamed::NotInTheWorld);
        }
        world.rename_player(who, new.as_bytes(), sessions, moves)
    }
}
