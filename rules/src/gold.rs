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
#[derive(Clone, Debug, Default)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handles::Handles;

    /// Two purses, and what all accounts have together.
    fn two() -> (Gold, Account, Account) {
        let mut handles = Handles::new();
        let mut gold = Gold::new();
        let mut purse = |kind| {
            let birth = handles.insert(()).unwrap();
            let purse = Account::Purse(kind, birth);
            assert!(gold.open(purse));
            purse
        };
        let (one, other) = (purse(0), purse(1));
        (gold, one, other)
    }

    fn sum(gold: &Gold) -> i64 {
        let all = (0..gold.accounts.len()).map(|n| *gold.accounts.at(n).unwrap().value());
        all.sum()
    }

    const FOUND: Account = Account::Outside(0);

    #[test]
    fn what_one_pays_the_other_gets() {
        let (mut gold, one, other) = two();
        assert_eq!(gold.pay(FOUND, one, 10), Ok(()));
        assert_eq!(gold.pay(one, other, 4), Ok(()));
        let has = [one, other, FOUND].map(|account| gold.has(account).unwrap());
        assert_eq!(has, [6, 4, -10]);
        assert_eq!(sum(&gold), 0);
    }

    #[test]
    fn nobody_pays_what_they_do_not_have() {
        let (mut gold, one, other) = two();
        gold.pay(FOUND, one, 10).unwrap();
        assert_eq!(gold.pay(one, other, 11), Err(CannotPay::TooLittle));
        assert_eq!(gold.pay(one, one, 11), Err(CannotPay::TooLittle));
        assert_eq!(gold.has(one), Some(10));
    }

    #[test]
    fn a_purse_holds_so_much_and_no_more() {
        let (mut gold, one, other) = two();
        gold.pay(FOUND, one, MOST).unwrap();
        gold.pay(FOUND, other, 1).unwrap();
        assert_eq!(gold.pay(other, one, 1), Err(CannotPay::TooMuch));
        assert_eq!(gold.pay(FOUND, one, 1), Err(CannotPay::TooMuch));
        // It stays where it is.
        assert_eq!(gold.pay(one, one, MOST), Ok(()));
        assert_eq!(
            (gold.has(one), gold.has(other)),
            (Some(MOST.into()), Some(1))
        );
        assert_eq!(sum(&gold), 0);
    }

    #[test]
    fn a_purse_goes_when_it_is_empty() {
        let (mut gold, one, _) = two();
        assert!(!gold.open(one));
        assert!(!gold.open(FOUND));
        gold.pay(FOUND, one, 1).unwrap();
        assert_eq!(gold.close(one), Err(CannotClose::NotEmpty));
        assert_eq!(gold.purses(), 2);
        gold.pay(one, FOUND, 1).unwrap();
        assert_eq!(gold.close(one), Ok(()));
        assert_eq!(gold.close(one), Err(CannotClose::NoPurse));
        assert_eq!(gold.purses(), 1);
        assert_eq!(gold.pay(FOUND, one, 1), Err(CannotPay::NoPurse));
    }
}
