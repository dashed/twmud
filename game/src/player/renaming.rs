//! The order in RenameChar. The command has already checked the target and the god.

use rules::name::FileName as Key;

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

/// Keep the player out of crash saves and both names out of ordinary saves
/// and mail until the command knows the result. A new process consults the
/// durable record instead.
#[derive(Default)]
pub struct HeldNames(Option<(CharacterId, [Key; 2])>);

impl HeldNames {
    pub fn who(&self) -> Option<CharacterId> {
        self.0.as_ref().map(|(who, _)| *who)
    }

    pub fn available(&self, name: &Key) -> bool {
        self.0
            .as_ref()
            .is_none_or(|(_, [from, to])| name != from && name != to)
    }

    #[must_use]
    pub fn hold(&mut self, who: CharacterId, old: &Key, new: &Key) -> bool {
        if self.0.is_some() {
            return false;
        }
        self.0 = Some((who, [*old, *new]));
        true
    }

    pub fn answered<E>(&mut self, result: &Result<(), NotRenamed<E>>) {
        if !matches!(result, Err(NotRenamed::Unsettled(_))) {
            self.0 = None;
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The two reserved names and another. Use the actual file spelling
    /// and a real character handle, including ordinary changes of capitals.
    /// Equality compares all sixteen bytes, including zero padding.
    #[kani::proof]
    #[kani::unwind(18)]
    fn neither_name_can_be_used_while_in_doubt() {
        let who = CharacterId::for_proof();
        let old = Key::of(b"Ann").unwrap();
        let new = Key::of(b"Bea").unwrap();
        let other = Key::of(b"Val").unwrap();
        let ann = Key::of(b"ANN").unwrap();
        let bea = Key::of(b"bea").unwrap();
        let mut held = HeldNames::default();
        assert!(held.hold(who, &old, &new));
        assert!(!held.hold(who, &new, &other));
        assert!(held.who() == Some(who));
        assert!(!held.available(&ann) && !held.available(&bea));
        assert!(held.available(&other));

        let answer: u8 = kani::any();
        let result = match answer {
            0 => Ok(()),
            1 => Err(NotRenamed::Taken),
            2 => Err(NotRenamed::Files(())),
            3 => Err(NotRenamed::NotAName),
            4 => Err(NotRenamed::NotInTheWorld),
            5 => Err(NotRenamed::NoFile),
            6 => Err(NotRenamed::AwaitingPayment),
            _ => Err(NotRenamed::Unsettled(())),
        };
        held.answered(&result);
        let free = answer < 7;
        assert!(held.available(&ann) == free && held.available(&bea) == free);
        assert!(held.available(&other));
        assert!(held.who() == (!free).then_some(who));
        assert!(held.hold(who, &new, &other) == free);
        kani::cover!(answer == 0);
        kani::cover!(answer == 1);
        kani::cover!(answer == 2);
        kani::cover!(answer == 3);
        kani::cover!(answer == 4);
        kani::cover!(answer == 5);
        kani::cover!(answer == 6);
        kani::cover!(!free);
    }
}
