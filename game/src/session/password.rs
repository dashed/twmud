//! What is kept of a password, and what it takes to be the right one.

use std::fmt;

use super::{Name, decide};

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

    /// Whether it is of the password that `crypt` is asked about.
    pub(super) fn is_of(&self, crypt: impl FnOnce(Salt) -> Option<Hash>) -> bool {
        let made = crypt(Salt([self.0[0], self.0[1]]));
        made.is_some_and(|made| decide::same_password(&self.0, &made.0))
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

    /// Whether it is the password that `crypt` is asked about.
    pub(super) fn is(&self, crypt: impl FnOnce(Salt) -> Option<Hash>) -> bool {
        match self {
            Password::Missing | Password::Unusable(_) => false,
            Password::Hash(hash) => hash.is_of(crypt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: &[u8] = b"Zovy.Z7R4g8x.";

    #[test]
    fn only_what_crypt_can_make_is_a_hash() {
        for length in 0..=KEPT.len() {
            let is_one = Hash::of(&KEPT[..length]).is_some();
            assert_eq!(is_one, length >= 10, "{length} letters");
        }
        for place in 0..KEPT.len() {
            for byte in 0..=u8::MAX {
                let mut bytes = KEPT.to_vec();
                bytes[place] = byte;
                let letter = matches!(byte, b'.'..=b'9' | b'A'..=b'Z' | b'a'..=b'z');
                assert_eq!(Hash::of(&bytes).is_some(), letter, "{byte} at {place}");
            }
        }
    }

    #[test]
    fn a_password_is_right_if_crypt_gives_the_same_again() {
        let kept = Password::saved(KEPT);
        assert_eq!(kept.as_bytes(), KEPT);
        assert!(kept.is(|salt| {
            assert_eq!(salt.as_bytes(), b"Zo");
            Hash::of(KEPT)
        }));
        // Without an answer, none is.
        assert!(!kept.is(|_| None));
        for place in 0..KEPT.len() {
            let mut other = KEPT.to_vec();
            other[place] = b'x';
            let same = other == KEPT || place >= 10;
            assert_eq!(kept.is(|_| Hash::of(&other)), same, "{place}");
        }
    }

    #[test]
    fn what_is_no_hash_has_no_password() {
        for bytes in [&b""[..], b"Z", b"Zo", b"*0", b"$1$abcdefgh$0123456789"] {
            let kept = Password::saved(bytes);
            assert_eq!(kept.as_bytes(), bytes, "the next save has the same");
            assert!(!kept.is(|_| Hash::of(KEPT)), "{kept:?}");
            assert!(!kept.is(|_| None), "{kept:?}");
        }
    }
}
