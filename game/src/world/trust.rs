//! How much a god is trusted: `TRUST_*` in structs.h. The order counts, and whoever has 0 is no god.

pub(crate) mod whom;

use super::live::{CharacterId, World};

/// `MAX_MORT`: the highest mortal level.
pub(crate) const HIGHEST_LEVEL: i32 = 125;
/// The greatest trust a player can have.
pub(crate) const MOST_TRUST: i8 = 10;
/// The least of them.
pub(crate) const GRUNT: i32 = 1;
pub(crate) const CREATOR: i32 = 2;
pub(crate) const SAINT: i32 = 3;
pub(crate) const DEMIGOD: i32 = 4;
/// `TRUST_LRGOD`
pub(crate) const LESSER_GOD: i32 = 5;
pub(crate) const GOD: i32 = 6;
/// `TRUST_GRGOD`
pub(crate) const GREAT_GOD: i32 = 7;
pub(crate) const LORD: i32 = 8;
/// `TRUST_IMP`, the highest that has a name.
pub(crate) const IMPLEMENTOR: i32 = 9;

use std::cmp::Ordering;

/// More is more, and whoever has none is no god. A save and `@set` have a number for it; everybody else
/// asks what it is enough for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Trust(i8);

impl Trust {
    pub const fn from_number(number: i8) -> Trust {
        Trust(number)
    }

    pub const fn number(self) -> i8 {
        self.0
    }

    /// `IS_GOD`, which also a number below 0 is.
    pub const fn is_god(self) -> bool {
        self.0 != 0
    }
}

// The names above are numbers, and some still write out others. As soon as nobody does, the names become a
// `Trust` and this goes: then it can be compared with nothing else.
// The other way round, `number < trust`, does not go: no `number < other.into()` would compile any more.
impl PartialEq<i32> for Trust {
    fn eq(&self, number: &i32) -> bool {
        i32::from(self.0) == *number
    }
}

impl PartialOrd<i32> for Trust {
    fn partial_cmp(&self, number: &i32) -> Option<Ordering> {
        i32::from(self.0).partial_cmp(number)
    }
}

/// The writer and the owner of the title must both still be there.
#[derive(Debug)]
pub(crate) struct Title {
    by: CharacterId,
    of: CharacterId,
}

impl Title {
    pub(crate) fn begin(world: &World, by: CharacterId, of: CharacterId) -> Option<Self> {
        let title = Self { by, of };
        title.holder(world)?;
        Some(title)
    }

    pub(crate) fn for_writer(&self, world: &World, by: Option<CharacterId>) -> Option<CharacterId> {
        if by != Some(self.by) {
            return None;
        }
        self.holder(world)
    }

    pub(crate) fn holder(&self, world: &World) -> Option<CharacterId> {
        self.current(|by, of| whom::right(world, by, of))
    }

    /// The editor holds the two identities. Each line asks again for the right.
    fn current(
        &self,
        ask: impl FnOnce(CharacterId, CharacterId) -> Result<whom::Right<whom::Title>, whom::Above>,
    ) -> Option<CharacterId> {
        let may = ask(self.by, self.of).ok()?;
        (may.by() != may.to()).then_some(may.to())
    }
}
