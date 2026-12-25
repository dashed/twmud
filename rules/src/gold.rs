//! All the gold there is, and how it goes from one to another.
//!
//! Every coin that somebody gets comes from somewhere, so there is one operation only:
//! [`Gold::pay`] takes from one [`Account`] and gives the same to another. Gold that was not there
//! before, and gold that goes for good, is paid by and to an account as well, which stands for the
//! world outside. So all accounts together always have 0, and whatever is in the purses is what came
//! from outside and has not gone back.

use crate::handles::Birth;
use crate::table::{Key, Table};

/// As much as fits into one purse: the largest `int` of the C++ server.
pub const MOST: u32 = 0x7fff_ffff;

/// Far more than can come from outside, or go there, one purse at a time.
const MOST_OUTSIDE: i64 = 0x4000_0000_0000_0000;

/// So many keys has each kind of account.
const BIRTHS: Key = 1 << 64;

/// Where gold can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
    /// What somebody has in hand, say, or a pile of coins. Whoever uses this numbers the kinds.
    Purse(u8, Birth),
    /// Where new gold comes from, and where gold goes for good. Each number stands for a reason.
    Outside(u8),
}

impl Account {
    /// Every account has a key of its own.
    fn key(self) -> Key {
        match self {
            Account::Outside(reason) => reason as Key,
            Account::Purse(kind, birth) => (kind as Key + 1) * BIRTHS + birth.key(),
        }
    }

    fn least(self) -> i64 {
        match self {
            Account::Purse(..) => 0,
            Account::Outside(_) => -MOST_OUTSIDE,
        }
    }

    fn most(self) -> i64 {
        match self {
            Account::Purse(..) => MOST as i64,
            Account::Outside(_) => MOST_OUTSIDE,
        }
    }
}

/// Why nothing was paid. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotPay {
    /// One of the purses is not there.
    NoPurse,
    /// Whoever pays has less than that.
    TooLittle,
    /// It does not fit.
    TooMuch,
}

/// Why a purse stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotClose {
    NoPurse,
    /// There is still gold in it, which has to be paid to somebody first.
    NotEmpty,
}

/// Nothing writes an account but [`Gold::pay`]:
///
/// ```compile_fail,E0616
/// # use rules::gold::Gold;
/// let mut gold = Gold::new();
/// gold.accounts = Default::default();
/// ```
///
/// And it is there once. Whoever kept a copy and put it back would have again what they paid since:
///
/// ```compile_fail,E0308
/// # use rules::gold::Gold;
/// fn before(gold: &Gold) -> Gold {
///     gold.clone()
/// }
/// ```
#[derive(Debug)]
pub struct Gold {
    /// An account of the world outside is here from the first time on that it is used.
    accounts: Table<i64>,
}

impl Gold {
    pub const fn new() -> Gold {
        Gold {
            accounts: Table::new(),
        }
    }

    /// What there is in an account. None if it is a purse that is not there. The world outside has
    /// less than nothing when more came from it than went back.
    pub fn has(&self, account: Account) -> Option<i64> {
        match (self.accounts.get(account.key()), account) {
            (Some(amount), _) => Some(*amount),
            (None, Account::Outside(_)) => Some(0),
            (None, Account::Purse(..)) => None,
        }
    }

    /// A new purse with nothing in it. False if the account is there already, with what is in it, as
    /// the world outside always is.
    #[must_use]
    pub fn open(&mut self, purse: Account) -> bool {
        if self.has(purse).is_some() {
            return false;
        }
        self.accounts.insert(purse.key(), 0);
        true
    }

    /// Takes away a purse with nothing in it. The world outside comes again when it is used.
    pub fn close(&mut self, purse: Account) -> Result<(), CannotClose> {
        match self.has(purse) {
            None => Err(CannotClose::NoPurse),
            Some(0) => {
                self.accounts.remove(purse.key());
                Ok(())
            }
            Some(_) => Err(CannotClose::NotEmpty),
        }
    }

    /// How many purses there are.
    pub fn purses(&self) -> usize {
        let mut purses = 0;
        let mut place = 0;
        while let Some(entry) = self.accounts.at(place) {
            if entry.key >= BIRTHS {
                purses += 1;
            }
            place += 1;
        }
        purses
    }

    /// The one way for gold to go anywhere. Whoever pays themselves has to have it, and has as much
    /// afterwards.
    pub fn pay(&mut self, from: Account, to: Account, amount: u32) -> Result<(), CannotPay> {
        let (has, had) = match (self.has(from), self.has(to)) {
            (Some(has), Some(had)) => (has, had),
            _ => return Err(CannotPay::NoPurse),
        };
        let amount = amount as i64;
        if has - amount < from.least() {
            return Err(CannotPay::TooLittle);
        }
        if from.key() == to.key() {
            return Ok(());
        }
        if had + amount > to.most() {
            return Err(CannotPay::TooMuch);
        }
        self.accounts.insert(from.key(), has - amount);
        self.accounts.insert(to.key(), had + amount);
        Ok(())
    }
}

impl Default for Gold {
    fn default() -> Gold {
        Gold::new()
    }
}
