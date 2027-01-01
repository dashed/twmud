//! What is kept of a password, and what it takes to be the right one.

use std::fmt;

use super::outside::{Change, Load, Name, Outside, is_there};
use super::{Sessions, decide};

/// What `crypt` of the C library mixes into a password: two letters, which its answer begins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Salt([u8; 2]);

impl Salt {
    /// For a new password, the first two letters of the character's name. One letter counts twice:
    /// alone it is no salt (compat/0103).
    pub(super) fn of(name: &Name) -> Salt {
        let mut letters = name.as_bytes().iter().copied();
        let first = letters.next().unwrap_or(b'.');
        Salt([first, letters.next().unwrap_or(first)])
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// What `crypt` makes of a password. That is 13 letters. The command `chpwd` of a god keeps the
/// first ten, so those are what counts: if a hash had to have all 13, nobody whose password a god
/// has changed could log in.
///
/// There is no other hash, so nothing shorter can be taken for one, and none of the newer kinds:
/// they begin with `$` and a longer salt, and their first ten letters are the same for every
/// password (compat/0132).
#[derive(Clone, PartialEq, Eq)]
pub struct Hash(Vec<u8>);

/// Without the letters: nobody should read them in a log or in the output of a test.
impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({} letters)", self.0.len())
    }
}

impl Hash {
    pub fn of(bytes: &[u8]) -> Option<Hash> {
        decide::is_hash(bytes).then(|| Hash(bytes.to_vec()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn response(&self, crypt: impl FnOnce(Salt) -> Option<Hash>) -> Option<Hash> {
        crypt(Salt([self.0[0], self.0[1]]))
    }

    /// Whether it is of the password that `crypt` is asked about.
    pub(super) fn is_of(&self, crypt: impl FnOnce(Salt) -> Option<Hash>) -> bool {
        self.response(crypt)
            .is_some_and(|made| decide::same_password(&self.0, &made.0))
    }
}

/// What a save has of the password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Password {
    /// Nothing. Nobody comes in with a password, and the player is told to ask for help.
    Missing,
    /// Something that is no hash: it was cut off or damaged, or is of another kind. Each password
    /// is wrong.
    Unusable(Unusable),
    Hash(Hash),
}

/// Kept for the next save, and for nothing else.
#[derive(Clone, PartialEq, Eq)]
pub struct Unusable(Vec<u8>);

impl fmt::Debug for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({} letters)", self.0.len())
    }
}

impl Password {
    pub fn saved(bytes: &[u8]) -> Password {
        if bytes.is_empty() {
            return Password::Missing;
        }
        Hash::of(bytes).map_or_else(
            || Password::Unusable(Unusable(bytes.to_vec())),
            Password::Hash,
        )
    }

    /// As it was in the save.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Password::Missing => &[],
            Password::Unusable(kept) => &kept.0,
            Password::Hash(hash) => &hash.0,
        }
    }

    /// A missing or unreadable password has no response to compare.
    pub(super) fn response(&self, crypt: impl FnOnce(Salt) -> Option<Hash>) -> Option<Hash> {
        match self {
            Password::Missing | Password::Unusable(_) => None,
            Password::Hash(hash) => hash.response(crypt),
        }
    }
}

/// The most bytes of a password, of which `crypt` looks at eight.
const LONGEST: usize = 10;

/// Whether somebody can choose this, and type it again at the next login. There a line that is only `!`
/// is the last line, and `^` changes the last line: [`crate::commands::Typing`].
fn can_be_one(typed: &[u8]) -> bool {
    (1..=LONGEST).contains(&typed.len()) && !typed.starts_with(b"^") && typed != b"!"
}

/// What is kept of a new password, or nothing if it cannot be one.
pub(super) fn hashed(outside: &mut impl Outside, name: &Name, typed: &[u8]) -> Option<Hash> {
    can_be_one(typed).then(|| outside.crypt(typed, Salt::of(name)))?
}

/// Why somebody who is away has no new password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPassword {
    Nobody,
    Illegal,
    /// Their save cannot be written, or they play.
    NotSaved,
}

/// Somebody who does not play has another password from now on, without being asked for the old one.
/// Only the letters of the hash that count are kept.
pub fn give(
    sessions: &mut Sessions,
    outside: &mut impl Outside,
    name: &Name,
    typed: &[u8],
) -> Result<(), NoPassword> {
    let Load::Found(_) = outside.load(sessions, name) else {
        return Err(NoPassword::Nobody);
    };
    let mut hash = hashed(outside, name, typed).ok_or(NoPassword::Illegal)?;
    hash.0.truncate(decide::COUNTED);
    let changed = outside.change(sessions, name, Change::Password(&hash));
    is_there(changed).then_some(()).ok_or(NoPassword::NotSaved)
}
